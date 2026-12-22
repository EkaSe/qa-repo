const path = require("node:path");
const vscode = require("vscode");
const { invoke } = require("./cli");
const { labels, fingerprint, filesystemPath, fileKey, workspaceModel, inside, bufferOverlays, detailIds, nextOutstanding, savedCase,
    resultFields, recentCaseHistory, recentHistoryLimit } = require("./model");
const { captureTarget, captureExistingTarget, recordFirstResult, editExistingResult } = require("./record");
const { createTestingPrototype } = require("./testing");

const outcomeOptions = ["passed", "failed", "skipped", "blocked"].map((status) => ({
    label: labels[status], status,
}));

async function chooseEdit(target, kind, draft, token, offerComment = false) {
    const saved = target.result;
    const title = `Case ${target.caseId} · ${labels[saved.status]} · Revision ${saved.revision}`;
    const discard = draft ? [{ label: "Discard Unsaved Draft", discard: true }] : [];
    if (kind === "outcome") {
        const options = [...outcomeOptions, { label: "Reset to Not Run", status: "not_run" }]
            .filter(({ status }) => status !== saved.status)
            .map(({ label, status }) => ({
                label,
                description: draft?.status === status ? "Unsaved draft" : undefined,
                edit: { kind, status },
            }));
        const comment = offerComment ? [{ label: "Edit Comment…", comment: true }] : [];
        return vscode.window.showQuickPick([...options, ...comment, ...discard], { title }, token);
    }

    const details = saved.details;
    if (details !== null && (typeof details !== "object" || Array.isArray(details))) {
        throw new Error("This result has non-object details. Edit its details from the CLI.");
    }
    const comment = details?.comment;
    if (comment !== undefined && (typeof comment !== "string" || /[\r\n]/.test(comment))) {
        throw new Error("Edit a multiline or structured comment with qar result comment in the CLI.");
    }
    const value = await vscode.window.showInputBox({
        title: `Comment · ${title}`,
        prompt: "Enter saves (empty clears the comment). Esc cancels.",
        value: draft ? draft.comment ?? "" : comment ?? "",
    }, token);
    if (value === undefined) return;
    const updated = value.trim() ? value : null;
    if (updated === (comment ?? null)) return draft ? { discard: true } : undefined;
    return { edit: { kind, comment: updated } };
}

function markerRange(range) {
    return new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character);
}

function activate(context) {
    const changed = new vscode.EventEmitter();
    const lensesChanged = new vscode.EventEmitter();
    const problems = vscode.languages.createDiagnosticCollection("qar");
    const icons = new Map(["outside", "unresolved"].map((status) => [
        status,
        vscode.window.createTextEditorDecorationType({
            gutterIconPath: vscode.Uri.joinPath(context.extensionUri, "icons", `${status}.png`),
            gutterIconSize: "contain",
        }),
    ]));
    const states = new Map();
    const metadataHover = vscode.window.createTextEditorDecorationType({
        backgroundColor: new vscode.ThemeColor("editor.hoverHighlightBackground"),
        borderColor: new vscode.ThemeColor("textLink.foreground"),
        borderStyle: "dotted",
        borderWidth: "0 0 1px 0",
    });
    const drafts = new Map();
    const prior = context.workspaceState.get("qar.activeRun");
    const saved = context.workspaceState.get("qar.activeRuns") ?? (prior ? { [prior.folder]: prior.id } : {});
    let disposed = false;
    let focused;
    let recording = false;
    let editorVersion = 0;
    let panelCursor;
    const bundled = context.asAbsolutePath(path.join("bin", process.platform === "win32" ? "qar.exe" : "qar"));
    const folders = () => vscode.env.remoteName ? [] : (vscode.workspace.workspaceFolders ?? [])
        .filter((folder) => folder.uri.scheme === "file");
    const keyOf = (folder) => folder.uri.toString();
    const call = (state, args, signal, input) => invoke(
        vscode.workspace.getConfiguration("qar").get("executablePath"),
        state.folder.uri.fsPath, args, signal, input, bundled,
    );

    function stateFor(uri) {
        if (uri?.scheme !== "file") {
            return;
        }
        const folder = vscode.workspace.getWorkspaceFolder(uri);
        return folder && states.get(keyOf(folder));
    }

    function activeState() {
        return stateFor(vscode.window.activeTextEditor?.document.uri) ?? states.get(focused) ??
            (states.size === 1 ? states.values().next().value : undefined);
    }

    async function chooseState() {
        if (activeState()) {
            return activeState();
        }
        const choices = [...states.values()].map((state) => ({
            label: state.folder.name, description: state.folder.uri.fsPath, state,
        }));
        if (choices.length === 0) {
            vscode.window.showInformationMessage("Open a local Git checkout in VS Code to use qar.");
            return;
        }
        return (await vscode.window.showQuickPick(choices, { placeHolder: "Choose a qar workspace folder" }))?.state;
    }

    const tree = vscode.window.createTreeView("qar.run", {
        treeDataProvider: {
            onDidChangeTreeData: changed.event,
            getTreeItem: (item) => item,
            getChildren: (item) => item ? item.children ?? [] : treeItems(),
        },
    });

    function editorCase(state) {
        const editor = vscode.window.activeTextEditor;
        const snapshot = state?.snapshot;
        if (!snapshot || !editor || stateFor(editor.document.uri) !== state) return;
        const file = snapshot.files.get(fileKey(editor.document.uri.fsPath));
        if (!file || !matches(editor.document, file)) return;
        const line = editor.selection.active.line;
        const row = file.cases.find((entry) => entry.identity === "assigned" && entry.range.start.line === line);
        const member = row && snapshot.members.get(row.id);
        if (member) {
            return {
                member,
                target: { uri: editor.document.uri, lineNumber: line + 1, caseId: member.id, runId: snapshot.run.id },
            };
        }
    }

    function resultItems(result) {
        return resultFields(result).map(([field, value]) => {
            const firstLine = value.split(/\r?\n/, 1)[0];
            const item = new vscode.TreeItem(`${field}: ${firstLine}${firstLine === value ? "" : "…"}`);
            item.tooltip = value;
            return item;
        });
    }

    function caseHistoryItem(state, runId, caseId) {
        const shown = state.history?.runId === runId && state.history.caseId === caseId ? state.history : undefined;
        const history = new vscode.TreeItem("Recent case history", vscode.TreeItemCollapsibleState.Expanded);
        history.id = `${runId}:case:${caseId}:history`;
        history.tooltip = `Final results from up to ${recentHistoryLimit} other closed runs in this checkout`;
        const load = new vscode.TreeItem(shown?.loading ? "Loading recent runs…" : shown ? "Refresh history" : "Load recent history");
        if (!shown?.loading) {
            load.command = { command: "qar.loadCaseHistory", title: load.label, arguments: [keyOf(state.folder), runId, caseId] };
        }
        history.children = [];
        if (shown?.error) {
            const error = new vscode.TreeItem("Could not load history");
            error.tooltip = shown.error;
            history.children.push(error);
        } else if (shown?.entries) {
            for (const { run, member } of shown.entries) {
                const item = new vscode.TreeItem(run.name || run.id.slice(0, 8), vscode.TreeItemCollapsibleState.Collapsed);
                item.id = `${history.id}:${run.id}`;
                item.description = `${labels[member.result?.status ?? "not_run"]} · ${run.closed_at.slice(0, 10)}`;
                item.tooltip = [member.label, member.original_path, `Closed: ${run.closed_at}`].join("\n");
                item.children = resultItems(member.result);
                history.children.push(item);
            }
            if (!shown.entries.length) history.children.push(new vscode.TreeItem("No matching case in the recent closed runs"));
        }
        history.children.push(load);
        return history;
    }

    async function loadCaseHistory(folder, runId, caseId) {
        const state = states.get(folder);
        if (!state || state.runId !== runId || editorCase(state)?.member.id !== caseId) return;
        state.history?.request.abort();
        const history = { runId, caseId, request: new AbortController(), loading: true };
        state.history = history;
        changed.fire(undefined);
        try {
            history.entries = await recentCaseHistory((args) => call(state, args, history.request.signal), caseId, runId);
        } catch (error) {
            if (!history.request.signal.aborted) history.error = error.message;
        } finally {
            history.loading = false;
            if (!disposed && state.history === history) changed.fire(undefined);
        }
    }

    function treeItems() {
        const state = activeState();
        const warnings = [];
        if (state?.problem) {
            const item = new vscode.TreeItem("qar could not refresh");
            item.description = state.problem;
            item.tooltip = state.problem;
            warnings.push(item);
        }
        const snapshot = state?.snapshot;
        if (!snapshot) {
            return warnings.length ? warnings : state?.runId ? [new vscode.TreeItem("Loading run…")] : [];
        }
        const run = snapshot.run;
        const progress = new vscode.TreeItem(`${run.completed}/${run.case_count} executed`);
        progress.description = run.state === "closed" ? "Closed" : "Open";
        const items = [...warnings, progress];
        if (snapshot.executionSources) {
            const { automation, manual, agent } = snapshot.executionSources;
            const sources = new vscode.TreeItem("Execution sources", vscode.TreeItemCollapsibleState.Collapsed);
            sources.id = `${run.id}:execution-sources`;
            sources.description = `Automation ${automation} · Manual ${manual} · Agent ${agent}`;
            sources.tooltip = sources.description;
            sources.children = [["Automation", automation], ["Manual", manual], ["Agent", agent]]
                .map(([label, count]) => {
                    const item = new vscode.TreeItem(label);
                    item.description = String(count);
                    return item;
                });
            items.push(sources);
        }
        const current = editorCase(state);
        if (!current) return [...items, new vscode.TreeItem("Place the cursor on a case checkbox row")];
        const { member, target } = current;
        const selected = new vscode.TreeItem(`#${member.id} · ${member.label || "Case"}`, vscode.TreeItemCollapsibleState.Expanded);
        selected.id = `${run.id}:case:${member.id}`;
        selected.children = resultItems(member.result);
        if (run.state === "open" && snapshot.absenceReliable) {
            const actions = member.result
                ? [["Change Status…", "qar.changeOutcome"], ["Edit Comment…", "qar.editComment"]]
                : [["Record Status…", "qar.recordResult"]];
            for (const [label, command] of actions) {
                const item = new vscode.TreeItem(label);
                item.iconPath = new vscode.ThemeIcon("edit");
                item.command = { command, title: label, arguments: [target] };
                selected.children.push(item);
            }
        }
        selected.children.push(caseHistoryItem(state, run.id, member.id));
        return [...items, selected];
    }

    function matches(document, file) {
        return file.sha256 === fingerprint(document.getText());
    }

    function paint(editor) {
        const document = editor.document;
        const file = stateFor(document.uri)?.snapshot?.files.get(fileKey(document.uri.fsPath));
        const byStatus = new Map();
        const hoverOnly = [];
        if (file && matches(document, file)) {
            for (const row of file.rows) {
                const hoverMessage = new vscode.MarkdownString();
                hoverMessage.appendText(row.message);
                const option = { range: markerRange(row.range), hoverMessage };
                if (!icons.has(row.status)) {
                    hoverOnly.push(option);
                    continue;
                }
                if (!byStatus.has(row.status)) {
                    byStatus.set(row.status, []);
                }
                byStatus.get(row.status).push(option);
            }
        }
        for (const [status, icon] of icons) {
            editor.setDecorations(icon, byStatus.get(status) ?? []);
        }
        editor.setDecorations(metadataHover, hoverOnly);
    }

    function publishProblems() {
        problems.clear();
        const open = new Map(vscode.workspace.textDocuments
            .filter((document) => document.uri.scheme === "file")
            .map((document) => [fileKey(document.uri.fsPath), document]));
        for (const state of states.values()) {
            if (!state.index || state.problem) {
                continue;
            }
            const root = path.join(filesystemPath(state.index.repository_root), state.index.managed_directory);
            for (const file of state.index.files) {
                if (!file.diagnostics.length) {
                    continue;
                }
                const absolute = path.join(root, ...file.path.split("/"));
                const document = open.get(fileKey(absolute));
                if (document && !matches(document, file)) {
                    continue;
                }
                const diagnostics = file.diagnostics.map((issue) => {
                    const item = new vscode.Diagnostic(markerRange(issue.range), issue.message);
                    item.code = issue.code;
                    item.source = "qar";
                    return item;
                });
                problems.set(document?.uri ?? vscode.Uri.file(absolute), diagnostics);
            }
        }
    }

    function outcomeLenses(document) {
        const snapshot = stateFor(document.uri)?.snapshot;
        const file = snapshot?.files.get(fileKey(document.uri.fsPath));
        if (snapshot?.run.state !== "open" || !snapshot.absenceReliable || !file || !matches(document, file)) {
            return [];
        }
        return file.cases.filter((row) =>
            row.identity === "assigned" && snapshot.members.get(row.id)?.result === null,
        ).flatMap((row) => {
            const target = { uri: document.uri, lineNumber: row.range.start.line + 1, caseId: row.id, runId: snapshot.run.id };
            const range = markerRange(row.range);
            return [
                new vscode.CodeLens(range, { title: "✓ Pass", command: "qar.quickPass", arguments: [target] }),
                new vscode.CodeLens(range, { title: "✗ Fail", command: "qar.quickFail", arguments: [target] }),
            ];
        });
    }

    function render() {
        if (disposed) {
            return;
        }
        const state = activeState();
        const run = state?.snapshot?.run;
        testing.sync(states);
        tree.description = run ? run.name || run.id.slice(0, 8) : undefined;
        void vscode.commands.executeCommand("setContext", "qar.runActive", !!state?.runId);
        void vscode.commands.executeCommand("setContext", "qar.runOpen", run?.state === "open");
        changed.fire(undefined);
        lensesChanged.fire(undefined);
        vscode.window.visibleTextEditors.forEach(paint);
        publishProblems();
    }

    function schedule(state, source) {
        if (disposed || !state.watching) {
            return;
        }
        state.needsIndex ||= source;
        clearTimeout(state.timer);
        state.timer = setTimeout(() => { void refresh(state); }, 140);
    }

    function watch(state) {
        const root = filesystemPath(state.index.repository_root);
        const managed = path.join(root, state.index.managed_directory);
        const signature = JSON.stringify([root, managed]);
        if (state.signature === signature) {
            return;
        }
        state.watchers.forEach((item) => item.dispose());
        state.signature = signature;
        state.watchers = [
            [managed, "**/*.md", true],
            [root, "qar.toml", true],
            [path.join(root, ".qar"), "runs.db", false],
        ].map(([directory, glob, source]) => {
            const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(directory), glob));
            for (const event of [watcher.onDidCreate, watcher.onDidChange, watcher.onDidDelete]) {
                event(() => schedule(state, source));
            }
            return watcher;
        });
    }

    async function readIndex(state, signal, read = (args, input) => call(state, args, signal, input)) {
        const disk = await read(["catalog", "index"]);
        const root = path.join(filesystemPath(disk.repository_root), disk.managed_directory);
        const dirty = new Map(vscode.workspace.textDocuments
            .filter((document) => document.uri.scheme === "file" && document.isDirty)
            .map((document) => [fileKey(document.uri.fsPath), document]));
        const overlays = bufferOverlays(disk, dirty);
        // Keep the index tied to the exact buffers sent to qar.
        const index = Object.keys(overlays).length ? await read(["catalog", "index", "--overlays"], {
            repository_root: disk.repository_root,
            managed_directory: disk.managed_directory,
            files: overlays,
        }) : disk;
        return { disk, index, root };
    }

    function visibleIds(index) {
        const root = path.join(filesystemPath(index.repository_root), index.managed_directory);
        const visible = new Set(vscode.window.visibleTextEditors
            .filter((editor) => editor.document.uri.scheme === "file")
            .map((editor) => fileKey(editor.document.uri.fsPath)));
        return detailIds(index, root, visible);
    }

    async function refresh(state, source = false) {
        if (!state || disposed) {
            return;
        }
        state.watching = true;
        state.needsIndex ||= source || !state.index;
        state.queued = true;
        if (state.pending) {
            return state.pending;
        }
        state.pending = (async () => {
            while (state.queued && !disposed && states.get(keyOf(state.folder)) === state) {
                state.queued = false;
                const controller = new AbortController();
                state.request = controller;
                const runId = state.runId;
                const source = state.needsIndex;
                state.needsIndex = false;
                try {
                    let index = state.index;
                    let catalogProblem;
                    if (source) {
                        try {
                            index = (await readIndex(state, controller.signal)).index;
                        } catch (error) {
                            index = undefined;
                            catalogProblem = error.message;
                            state.needsIndex = true;
                        }
                    }
                    if (controller.signal.aborted) {
                        continue;
                    }
                    state.index = index;
                    if (index) {
                        watch(state);
                    }
                    const run = runId && await call(state, ["run", "view", runId],
                        controller.signal, index ? visibleIds(index) : []);
                    if (!controller.signal.aborted) {
                        const positions = index ?? {
                            repository_root: state.folder.uri.fsPath, managed_directory: "",
                            files: [], absence_reliable: false,
                        };
                        state.snapshot = run ? workspaceModel(positions, run) : undefined;
                        state.problem = catalogProblem;
                    }
                } catch (error) {
                    if (!controller.signal.aborted) {
                        state.snapshot = undefined;
                        state.problem = error.message;
                        if (source) {
                            state.needsIndex = true;
                        }
                    }
                }
                render();
            }
        })().finally(() => {
            state.pending = undefined;
            if (state.queued && !disposed && states.get(keyOf(state.folder)) === state) {
                void refresh(state);
            }
        });
        return state.pending;
    }

    async function select(state, id) {
        state.request?.abort();
        state.history?.request.abort();
        state.history = undefined;
        state.runId = id;
        state.selection += 1;
        state.snapshot = undefined;
        state.problem = undefined;
        if (id) {
            saved[keyOf(state.folder)] = id;
        } else {
            delete saved[keyOf(state.folder)];
        }
        focused = keyOf(state.folder);
        render();
        await context.workspaceState.update("qar.activeRuns", { ...saved });
        if (state.runId === id && (id || state.index)) {
            await refresh(state, true);
        }
    }

    async function runCommand(action) {
        const state = await chooseState();
        if (!state) {
            return;
        }
        try {
            if (action === "refresh") {
                await refresh(state, true);
            } else if (action === "deactivate") {
                await select(state, undefined);
            } else if (action === "pick") {
                const data = await call(state, ["run", "list"]);
                const choices = data.runs.map((run) => ({
                    label: run.name || "Unnamed run",
                    description: `${run.completed}/${run.case_count} · ${run.state}`,
                    detail: `${run.created_at} · ${run.id}`,
                    run,
                }));
                if (!choices.length) {
                    vscode.window.showInformationMessage("No qar runs yet. Use qar: Start Run.");
                    return;
                }
                const choice = await vscode.window.showQuickPick(choices, {
                    placeHolder: "Select an existing qar run", matchOnDescription: true, matchOnDetail: true,
                });
                if (choice && states.get(keyOf(state.folder)) === state) {
                    await select(state, choice.run.id);
                }
            } else if (action === "close") {
                const run = state.snapshot?.run;
                if (run?.state !== "open") {
                    return;
                }
                const confirm = await vscode.window.showWarningMessage(
                    `Close ${run.name || run.id}?`, { modal: true, detail: "Closure freezes its outcomes and annotations." }, "Close Run",
                );
                if (confirm === "Close Run" && state.runId === run.id && states.get(keyOf(state.folder)) === state) {
                    try {
                        await call(state, ["run", "close", run.id]);
                    } finally {
                        await refresh(state);
                    }
                }
            } else {
                const requireSaved = async () => {
                    const disk = await call(state, ["catalog", "index"]);
                    if (disposed || states.get(keyOf(state.folder)) !== state) {
                        throw new Error("The selected workspace folder is no longer open.");
                    }
                    const root = filesystemPath(disk.repository_root);
                    const managed = path.join(root, disk.managed_directory);
                    if (vscode.workspace.textDocuments.some((document) =>
                        document.uri.scheme === "file" && document.isDirty &&
                        (inside(managed, document.uri.fsPath) || fileKey(document.uri.fsPath) === fileKey(path.join(root, "qar.toml"))))) {
                        throw new Error("Save the managed Markdown files and qar.toml before continuing.");
                    }
                };
                await requireSaved();
                if (action === "start") {
                    const name = await vscode.window.showInputBox({
                        title: "Start qar Run", prompt: "Run name (optional)", validateInput: (text) =>
                            text && !text.trim() ? "Enter a name or leave this blank." : undefined,
                    });
                    if (name === undefined) {
                        return;
                    }
                    await requireSaved();
                    const run = await call(state, ["run", "create", ...(name ? ["--name", name] : [])]);
                    await select(state, run.id);
                } else {
                    const confirm = await vscode.window.showWarningMessage("Assign missing qar case IDs?",
                        { modal: true, detail: "qar fix updates saved Markdown files in the managed directory." }, "Assign IDs");
                    if (confirm !== "Assign IDs") {
                        return;
                    }
                    await requireSaved();
                    try {
                        const report = await call(state, ["fix"]);
                        vscode.window.showInformationMessage(`qar assigned ${report.assigned} IDs in ${report.changed_files.length} files.`);
                    } finally {
                        await refresh(state, true);
                    }
                }
            }
        } catch (error) {
            vscode.window.showErrorMessage(error.message);
            if (action === "start") {
                await refresh(state, true);
            }
        }
    }

    async function revealCase(folderKey, runId, id) {
        const state = states.get(folderKey);
        const location = state?.snapshot?.locations.find((entry) => entry.id === id);
        if (!location || state.runId !== runId) {
            return;
        }
        const document = await vscode.workspace.openTextDocument(vscode.Uri.file(location.absolute));
        const file = state.snapshot?.files.get(fileKey(location.absolute));
        if (state.runId !== runId || !file || !matches(document, file)) {
            schedule(state, true);
            vscode.window.showInformationMessage("The checklist changed. Try navigating again after refresh.");
            return;
        }
        const range = markerRange(location.range);
        return vscode.window.showTextDocument(document, { selection: new vscode.Range(range.start, range.start) });
    }

    async function navigate(direction) {
        const state = activeState();
        const editor = vscode.window.activeTextEditor;
        const location = nextOutstanding(state?.snapshot?.locations ?? [],
            editor && fileKey(editor.document.uri.fsPath), editor?.selection.active.line, direction);
        if (location) {
            await revealCase(keyOf(state.folder), state.runId, location.id);
        } else {
            vscode.window.showInformationMessage("This run has no located outstanding cases.");
        }
    }

    async function updateResult(action, editorContext, token, nativeCase) {
        if (recording) {
            return;
        }
        const contextual = editorContext?.uri?.scheme === "file" && Number.isInteger(editorContext.lineNumber);
        const editor = contextual
            ? vscode.window.visibleTextEditors.find((item) => item.document.uri.toString() === editorContext.uri.toString())
            : vscode.window.activeTextEditor;
        const document = editor?.document;
        const state = stateFor(document?.uri);
        const activeRun = state?.runId;
        if (!state?.snapshot || !activeRun) {
            vscode.window.showInformationMessage("Select a qar run and place the cursor on a case row.");
            return;
        }
        const expectedRun = nativeCase?.runId ?? editorContext?.runId;
        const expectedCase = nativeCase?.id ?? editorContext?.caseId;
        if (expectedRun && expectedRun !== activeRun) return;

        const line = contextual ? editorContext.lineNumber - 1 : editor.selection.active.line;
        const version = document.version;
        const executable = vscode.workspace.getConfiguration("qar").get("executablePath");
        const selection = state.selection;
        const sameRun = () => !disposed && states.get(keyOf(state.folder)) === state && state.selection === selection;
        let checkedVersion;
        const sameTarget = () => !token?.isCancellationRequested && sameRun() && vscode.window.visibleTextEditors.includes(editor) &&
            (contextual || (vscode.window.activeTextEditor === editor && editor.selection.active.line === line)) &&
            document.version === version && (checkedVersion === undefined || editorVersion === checkedVersion) &&
            vscode.workspace.getConfiguration("qar").get("executablePath") === executable;
        let attempted = false;
        let draft;
        recording = true;
        try {
            let target;
            const file = fileKey(document.uri.fsPath);
            const sha256 = fingerprint(document.getText());
            const read = (args, input) => invoke(executable, state.folder.uri.fsPath, args, undefined, input, bundled);
            const callForTarget = async (args) => {
                if (args[0] !== "catalog") {
                    return read(args);
                }
                checkedVersion = editorVersion;
                const { disk, index, root } = await readIndex(state, undefined, read);
                if (!savedCase(disk, root, target.fileKey, target.caseId)) {
                    throw new Error("Save the case with a unique ID and resolve any saved catalog errors before recording.");
                }
                return index;
            };

            let observedModel = state.snapshot;
            if (nativeCase) {
                const location = observedModel.locations.find((row) =>
                    row.id === nativeCase.id && fileKey(row.absolute) === file && row.range.start.line === line);
                if (!location || !sameTarget()) return;
                const observed = await read(["run", "cases", activeRun, "--id", nativeCase.id]);
                if (!sameTarget()) return;
                observedModel = workspaceModel(state.index, observed);
                action = observedModel.members.get(nativeCase.id)?.result ? "outcome" : "first";
            }
            if (action === "comment" || action === "outcome") {
                if (!nativeCase) {
                    const initial = captureExistingTarget(observedModel, file, line, sha256);
                    if (expectedCase && initial.caseId !== expectedCase) return;
                    const observed = await read(["run", "cases", activeRun, "--id", initial.caseId]);
                    if (!sameTarget()) return;
                    observedModel = workspaceModel(state.index, observed);
                }
                if (!sameTarget()) {
                    return;
                }
                target = captureExistingTarget(observedModel, file, line, sha256);
                if (expectedCase && target.caseId !== expectedCase) return;
                const prefix = `${keyOf(state.folder)}:${target.runId}:${target.caseId}:`;
                let key = prefix + action;
                let choice = await chooseEdit(target, action, drafts.get(key), token, !!nativeCase);
                if (choice?.comment && sameTarget()) {
                    key = prefix + "comment";
                    choice = await chooseEdit(target, "comment", drafts.get(key), token);
                }
                if (choice?.discard) {
                    drafts.delete(key);
                    return;
                }
                draft = choice?.edit;
                if (!draft) {
                    return;
                }
                drafts.set(key, draft);
                if (sameTarget()) {
                    attempted = true;
                    if (await editExistingResult(callForTarget, target, draft, sameTarget)) {
                        drafts.delete(key);
                    }
                }
            } else {
                target = captureTarget(observedModel, file, line, sha256);
                if (expectedCase && target.caseId !== expectedCase) return;
                if (editorContext?.caseId) editor.selection = new vscode.Selection(line, 0, line, 0);
                let status = { pass: "passed", fail: "failed" }[action];
                if (!status) {
                    status = (await vscode.window.showQuickPick(outcomeOptions, {
                        placeHolder: `Record a result for case ${target.caseId}`,
                    }, token))?.status;
                }
                if (status && sameTarget()) {
                    attempted = true;
                    await recordFirstResult(callForTarget, target, status, sameTarget);
                }
            }
        } catch (error) {
            if (sameRun()) {
                if (error.code === "result_exists") {
                    vscode.window.showWarningMessage("This case already has a saved result. qar kept it.");
                } else if (error.code === "run_closed") {
                    if (draft?.kind === "comment" && draft.comment !== null) {
                        void vscode.window.showWarningMessage("This run is closed. The comment was not saved.", "Copy Draft")
                            .then((choice) => choice === "Copy Draft" && vscode.env.clipboard.writeText(draft.comment))
                            .catch(() => vscode.window.showWarningMessage("VS Code could not copy the draft."));
                    } else {
                        vscode.window.showWarningMessage("This run is closed. The result was not changed.");
                    }
                } else if (error.code === "identity_not_configured") {
                    vscode.window.showWarningMessage("Configure your writer with qar config identity --from-git or set a name and email explicitly.");
                } else if (draft) {
                    vscode.window.showWarningMessage(`${error.message} Reopen the edit to review the saved result and your draft.`);
                } else {
                    vscode.window.showWarningMessage(error.message);
                }
            }
        } finally {
            if (attempted && sameRun()) {
                await refresh(state, true);
            }
            recording = false;
        }
    }

    function stop(state) {
        clearTimeout(state.timer);
        state.request?.abort();
        state.history?.request.abort();
        state.watchers.forEach((watcher) => watcher.dispose());
    }

    function syncFolders() {
        const available = folders();
        const keys = new Set(available.map(keyOf));
        for (const [key, state] of states) {
            if (!keys.has(key)) {
                stop(state);
                states.delete(key);
            }
        }
        for (const folder of available) {
            const key = keyOf(folder);
            if (!states.has(key)) {
                const state = { folder, runId: saved[key], watchers: [], selection: 0 };
                states.set(key, state);
                if (state.runId) {
                    void refresh(state, true);
                }
            }
        }
        render();
    }

    function editorChanged(document) {
        const state = stateFor(document.uri);
        if (state && (path.extname(document.fileName) === ".md" || path.basename(document.fileName) === "qar.toml")) {
            editorVersion += 1;
            schedule(state, true);
        }
    }

    const testing = createTestingPrototype(vscode, async (row, token) => {
        const editor = await revealCase(row.folder, row.runId, row.id);
        if (editor && !token.isCancellationRequested) {
            await updateResult("first", {
                uri: editor.document.uri, lineNumber: editor.selection.active.line + 1,
            }, token, row);
        }
    }, (state, location) => {
        const file = fileKey(location.absolute);
        const document = vscode.workspace.textDocuments.find((item) =>
            item.uri.scheme === "file" && fileKey(item.uri.fsPath) === file);
        return !document || matches(document, state.snapshot.files.get(file));
    });

    const timer = setInterval(() => {
        for (const state of states.values()) {
            if (state.runId && !state.pending && (!state.snapshot || state.snapshot.run.state === "open")) {
                void refresh(state);
            }
        }
    }, 3500);

    context.subscriptions.push(
        changed, lensesChanged, problems, tree, metadataHover, ...icons.values(),
        vscode.languages.registerCodeLensProvider({ scheme: "file", language: "markdown" }, {
            onDidChangeCodeLenses: lensesChanged.event,
            provideCodeLenses: outcomeLenses,
        }),
        { dispose() { disposed = true; testing.dispose(); clearInterval(timer); states.forEach(stop); } },
        ...Object.entries({
            pickRun: "pick", refresh: "refresh", clearRun: "deactivate", startRun: "start",
            closeRun: "close", assignIds: "fix", validateCatalog: "refresh",
        }).map(([name, action]) => vscode.commands.registerCommand(`qar.${name}`, () => runCommand(action))),
        ...Object.entries({ quickPass: "pass", quickFail: "fail", recordResult: "first", editComment: "comment", changeOutcome: "outcome" })
            .map(([name, action]) => vscode.commands.registerCommand(`qar.${name}`, (context) => updateResult(action, context))),
        vscode.commands.registerCommand("qar.revealCase", revealCase),
        vscode.commands.registerCommand("qar.loadCaseHistory", loadCaseHistory),
        vscode.commands.registerCommand("qar.nextOutstanding", () => navigate(1)),
        vscode.commands.registerCommand("qar.previousOutstanding", () => navigate(-1)),
        vscode.workspace.onDidChangeWorkspaceFolders(syncFolders),
        vscode.workspace.onDidChangeConfiguration((event) => {
            if (event.affectsConfiguration("qar.executablePath")) {
                for (const state of states.values()) {
                    if (state.watching) {
                        state.request?.abort();
                        void refresh(state, true);
                    }
                }
            }
        }),
        vscode.window.onDidChangeActiveTextEditor((editor) => {
            const state = stateFor(editor?.document.uri);
            if (state) {
                focused = keyOf(state.folder);
            }
            render();
        }),
        vscode.window.onDidChangeTextEditorSelection(({ textEditor, selections }) => {
            if (textEditor !== vscode.window.activeTextEditor) return;
            const cursor = `${textEditor.document.uri}:${selections[0]?.active.line}`;
            if (cursor === panelCursor) return;
            panelCursor = cursor;
            changed.fire(undefined);
        }),
        vscode.window.onDidChangeVisibleTextEditors((editors) => {
            render();
            for (const state of new Set(editors.map((editor) => stateFor(editor.document.uri)))) {
                if (state?.runId) {
                    schedule(state, false);
                }
            }
        }),
        vscode.window.onDidChangeWindowState(({ focused }) => {
            if (focused) {
                states.forEach((state) => schedule(state, true));
            }
        }),
        vscode.workspace.onDidChangeTextDocument(({ document, contentChanges }) => {
            if (contentChanges.length) {
                editorChanged(document);
                testing.sync(states);
                for (const editor of vscode.window.visibleTextEditors) {
                    if (editor.document === document) {
                        paint(editor);
                    }
                }
            }
        }),
        vscode.workspace.onDidSaveTextDocument(editorChanged),
        vscode.workspace.onDidCloseTextDocument(editorChanged),
    );
    syncFolders();
}

module.exports = { activate };
