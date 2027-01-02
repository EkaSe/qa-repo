const path = require("node:path");
const fs = require("node:fs/promises");
const vscode = require("vscode");
const { invoke } = require("./cli");
const { labels, fingerprint, filesystemPath, fileKey, workspaceModel, inside, bufferOverlays, detailIds, nextOutstanding, savedCase,
    resultFields, exportFilename, filterCases, showCatalogCase, rebaseRange, closeAdvice, isCatalogDocument } = require("./model");
const { captureTarget, captureExistingTarget, recordFirstResult, editExistingResult, ensureCurrent } = require("./record");
const { createTestingPrototype } = require("./testing");
const { createRefreshScheduler } = require("./refresh");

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
    const logs = vscode.window.createOutputChannel("qar", { log: true });
    logs.info(`Activated qar ${context.extension.packageJSON.version}`);
    const lensCache = new Map();
    let lensSignature;
    let diagnosticSignatures = new Map();
    const benchmarkStatuses = context.extensionMode === vscode.ExtensionMode.Test ? new vscode.EventEmitter() : undefined;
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
    const testLinkHint = vscode.window.createTextEditorDecorationType({
        after: { contentText: "↗", margin: "0 0 0 0.4em", color: new vscode.ThemeColor("textLink.foreground") },
    });
    const drafts = new Map();
    const prior = context.workspaceState.get("qar.activeRun");
    const saved = context.workspaceState.get("qar.activeRuns") ?? (prior ? { [prior.folder]: prior.id } : {});
    let disposed = false;
    let focused;
    let recording = false;
    let panelCursor;
    const bundled = context.asAbsolutePath(path.join("bin", process.platform === "win32" ? "qar.exe" : "qar"));
    const folders = () => vscode.env.remoteName ? [] : (vscode.workspace.workspaceFolders ?? [])
        .filter((folder) => folder.uri.scheme === "file");
    const keyOf = (folder) => folder.uri.toString();
    const loggedInvoke = async (executable, root, args, signal, input, bundled) => {
        const command = args.slice(0, 2).join(" ");
        const start = Date.now();
        try {
            const result = await invoke(executable, root, args, signal, input, bundled);
            logs.debug(`${command} completed in ${Date.now() - start}ms`);
            if (args[0] === "result" || args[0] === "fix" ||
                ["create", "close", "include", "exclude"].includes(args[1])) logs.info(`${command} succeeded`);
            return result;
        } catch (error) {
            if (error.name !== "AbortError") logs.error(`${command} failed (${error.code ?? "process"}): ${error.message}`);
            throw error;
        }
    };
    const call = (state, args, signal, input) => loggedInvoke(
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

    function createView(id, rootItems) {
        return vscode.window.createTreeView(id, {
            treeDataProvider: {
                onDidChangeTreeData: changed.event,
                getTreeItem: (item) => item,
                getChildren: (item) => item
                    ? typeof item.children === "function" ? item.children() : item.children ?? [] : rootItems(),
            },
        });
    }

    const tree = createView("qar.run", treeItems);
    const caseTree = createView("qar.case", caseItems);

    function catalogFile(index, absolute) {
        return index?.files.find((file) => fileKey(path.join(filesystemPath(index.repository_root),
            index.managed_directory, ...file.path.split("/"))) === fileKey(absolute));
    }

    function editorRow(state) {
        const editor = vscode.window.activeTextEditor;
        if (!state || !editor || stateFor(editor.document.uri) !== state) return;
        const file = state.snapshot ? state.snapshot.files.get(fileKey(editor.document.uri.fsPath))
            : catalogFile(state.index, editor.document.uri.fsPath);
        if (!file || !matches(editor.document, file)) return;
        return file.cases.find((entry) => entry.identity === "assigned" &&
            entry.range.start.line === editor.selection.active.line);
    }

    function editorCase(state) {
        const snapshot = state?.snapshot;
        if (!snapshot) return;
        const row = editorRow(state);
        const member = row && (snapshot.members.get(row.id) ?? snapshot.excluded.get(row.id) ??
            { id: row.id, label: "Outside run", included: false, result: null });
        if (member) {
            return {
                member,
                target: { uri: vscode.window.activeTextEditor.document.uri, lineNumber: row.range.start.line + 1,
                    caseId: member.id, runId: snapshot.run.id },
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
        const shown = state.history?.caseId === caseId && state.history.runId === runId ? state.history : undefined;
        const history = new vscode.TreeItem("Recent case history", vscode.TreeItemCollapsibleState.Expanded);
        history.id = JSON.stringify([keyOf(state.folder), runId, caseId, "history"]);
        if (!runId) history.description = `#${caseId}`;
        history.tooltip = "Recent local and shared closed runs";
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
            for (const warning of shown.warnings) {
                const item = new vscode.TreeItem("History warning");
                item.description = warning;
                item.tooltip = warning;
                history.children.push(item);
            }
            for (const { run, member, archive_path: archivePath } of shown.entries) {
                const item = new vscode.TreeItem(run.name || run.id.slice(0, 8), vscode.TreeItemCollapsibleState.Collapsed);
                item.id = `${history.id}:${run.id}`;
                item.description = `${labels[member.result?.status ?? "not_run"]} · ${run.closed_at.slice(0, 10)}${archivePath ? " · Shared" : ""}`;
                item.tooltip = [member.label, member.original_path, `Closed: ${run.closed_at}`, archivePath].filter(Boolean).join("\n");
                item.children = resultItems(member.result);
                history.children.push(item);
            }
            if (!shown.entries.length) history.children.push(new vscode.TreeItem("No matching case in the recent closed runs"));
        }
        history.children.push(load);
        return history;
    }

    async function loadCaseHistory(folder, runId, caseId) {
        runId ??= undefined;
        const state = states.get(folder);
        if (!state || state.runId !== runId || editorRow(state)?.id !== caseId) return;
        state.history?.request.abort();
        const history = { runId, caseId, request: new AbortController(), loading: true };
        state.history = history;
        changed.fire(undefined);
        try {
            const args = ["case", "history", caseId, ...(runId ? ["--exclude-run", runId] : [])];
            Object.assign(history, await call(state, args, history.request.signal));
        } catch (error) {
            if (!history.request.signal.aborted) history.error = error.message;
        } finally {
            history.loading = false;
            if (!disposed && state.history === history) changed.fire(undefined);
        }
    }

    function caseAttributeItem(state, caseId) {
        const group = new vscode.TreeItem("Execution attributes", vscode.TreeItemCollapsibleState.Collapsed);
        const folderKey = keyOf(state.folder);
        group.id = JSON.stringify([folderKey, caseId, "attributes"]);
        const flags = state.attributes?.[caseId];
        if (state.attributeProblem) {
            const problem = new vscode.TreeItem("Could not load execution attributes");
            problem.tooltip = state.attributeProblem;
            group.children = [problem];
        } else if (state.attributes) {
            group.children = [["Automated", "automation", flags?.automated],
                ["Agent-executed", "agent", flags?.agent_executed]].map(([label, source, enabled]) => {
                const item = new vscode.TreeItem(`${label}: ${enabled ? "On" : "Off"}`);
                item.tooltip = enabled ? `Turn off ${label}` : `Turn on ${label}`;
                item.command = { command: "qar.setCaseAttribute", title: item.tooltip,
                    arguments: [folderKey, caseId, source, !enabled] };
                return item;
            });
        }
        return group;
    }

    async function setCaseAttribute(folder, caseId, source, enabled) {
        const state = states.get(folder);
        if (!state || editorRow(state)?.id !== caseId) return;
        try {
            await call(state, ["case", "set-attribute", caseId, source, enabled ? "on" : "off"]);
        } catch (error) {
            vscode.window.showWarningMessage(error.message);
        } finally {
            await refresh(state);
        }
    }

    const catalogTypes = [["automation", "Automated"], ["agent", "Agent-executed"], ["manual", "Manual"]];

    function markExecution(item, state, id) {
        const flags = state.attributes?.[id];
        const automation = flags?.automated;
        const agent = flags?.agent_executed;
        if (!automation && !agent) return;
        item.iconPath = new vscode.ThemeIcon(automation && agent ? "layers" : automation ? "gear" : "hubot");
        item.description = [item.description, automation && "Automated", agent && "Agent-executed"]
            .filter(Boolean).join(" · ");
    }

    function catalogItems(state) {
        const index = state.index;
        const folderKey = keyOf(state.folder);
        const hidden = state.hiddenCatalogTypes ?? new Set();
        const sourceFiles = index?.files ?? [];
        const files = sourceFiles.flatMap((file) => {
            const rows = file.cases.filter((row) => showCatalogCase(row, state.attributes, hidden));
            if (!rows.length) return [];
            const group = new vscode.TreeItem(file.path, vscode.TreeItemCollapsibleState.Expanded);
            group.id = JSON.stringify([folderKey, file.path]);
            group.children = rows.map((row) => {
                const item = new vscode.TreeItem(`${row.id ? `#${row.id}` : "Unassigned"} · ${row.label}`);
                item.id = JSON.stringify([folderKey, file.path, row.case_index]);
                item.command = { command: "qar.openCatalogCase", title: "Open Case",
                    arguments: [folderKey, file.path, row.case_index, file.sha256] };
                if (row.identity === "assigned") markExecution(item, state, row.id);
                return item;
            });
            return [group];
        });
        const hasCases = sourceFiles.some((file) => file.cases.length);
        if (!hasCases && !state.problem) return [];
        const select = new vscode.TreeItem("Select a run");
        select.command = { command: "qar.pickRun", title: select.label, arguments: [state.folder.uri] };
        const items = [select];
        if (hasCases) {
            const catalog = new vscode.TreeItem("All cases", vscode.TreeItemCollapsibleState.Expanded);
            catalog.id = JSON.stringify([folderKey, "catalog"]);
            if (hidden.size) {
                catalog.description = `Hiding: ${catalogTypes.filter(([value]) => hidden.has(value))
                    .map(([, label]) => label).join(", ")}`;
            }
            catalog.children = files.length ? files : [new vscode.TreeItem("No cases match the filters")];
            items.push(catalog);
        }
        return items;
    }

    function selectedCaseItem(state, id, label) {
        const item = new vscode.TreeItem(`Selected case #${id}`, vscode.TreeItemCollapsibleState.Expanded);
        item.id = JSON.stringify([keyOf(state.folder), state.runId, id, "selected"]);
        item.description = label;
        return item;
    }

    function automatedTestItems(state, caseId) {
        if (!state.testLinks.has(caseId)) return [];
        const item = new vscode.TreeItem("Open Automated Test");
        item.command = { command: "qar.openAutomatedTest", title: item.label };
        return [item];
    }

    function discoveryProviders() {
        return vscode.extensions.all.flatMap(({ packageJSON }) => {
            const provider = packageJSON.qarTestDiscovery;
            const declared = (command) => typeof command === "string" &&
                packageJSON.contributes?.commands?.some((entry) => entry.command === command);
            return provider?.version === 1 && declared(provider.command)
                ? [{ command: provider.command, indexCommand: declared(provider.indexCommand) ? provider.indexCommand : undefined,
                    watch: Array.isArray(provider.watch) ? provider.watch.filter((glob) => typeof glob === "string") : [] }]
                : [];
        });
    }

    function testTarget(target) {
        return typeof target?.path === "string" &&
            !target.path.split("/").some((part) => !part || part === "." || part === ".." ||
                part.toLowerCase() === ".git" || /[\\:\0]/.test(part)) &&
            typeof target.label === "string" && !!target.label.trim() &&
            Number.isSafeInteger(target.line) && target.line >= 0;
    }

    async function findAutomatedTests(root, caseId, providers, token) {
        const found = await Promise.allSettled([...new Set(providers)].map((command) =>
            vscode.commands.executeCommand(command, { repositoryRoot: root, caseId })));
        const targets = new Map();
        let failed = false;
        for (const result of found) {
            if (result.status === "rejected" || !Array.isArray(result.value)) {
                failed = true;
                logs.warn(`Automated test discovery failed: ${result.reason?.message ?? "Invalid provider response"}`);
                continue;
            }
            for (const target of result.value) {
                if (!testTarget(target)) continue;
                targets.set(JSON.stringify([fileKey(path.join(root, target.path)), target.line]), {
                    label: target.label, description: `${target.path}:${target.line + 1}`, target,
                });
            }
        }
        const choices = [];
        if (targets.size && !token?.isCancellationRequested) {
            const canonicalRoot = await fs.realpath(root).catch(() => undefined);
            for (const choice of targets.values()) {
                if (!canonicalRoot || token?.isCancellationRequested) break;
                const { target } = choice;
                try {
                    const absolute = await fs.realpath(path.join(root, target.path));
                    if (!inside(canonicalRoot, absolute)) continue;
                    const uri = vscode.Uri.file(absolute);
                    const document = await vscode.workspace.openTextDocument(uri);
                    if (document.isDirty || target.line >= document.lineCount) continue;
                    const line = document.lineAt(target.line);
                    const position = new vscode.Position(target.line, line.firstNonWhitespaceCharacterIndex);
                    choices.push({ label: choice.label, description: choice.description, targetUri: uri,
                        targetRange: line.range, targetSelectionRange: new vscode.Range(position, position) });
                } catch (error) {
                    logs.warn(`Could not read the linked automated test: ${error.message}`);
                }
            }
        }
        return { choices, failed };
    }

    async function openAutomatedTest() {
        const state = activeState();
        const caseId = editorRow(state)?.id;
        if (!caseId || !state?.index) {
            vscode.window.showInformationMessage("Place the cursor on a qar case with a unique ID.");
            return;
        }
        const providers = discoveryProviders().map(({ command }) => command);
        if (!providers.length) {
            vscode.window.showInformationMessage("Install a qar discovery extension, such as qar rust, to open linked automated tests.");
            return;
        }
        const root = filesystemPath(state.index.repository_root);
        const { choices, failed } = await findAutomatedTests(root, caseId, providers);
        if (failed) vscode.window.showWarningMessage("A qar discovery provider failed. See the qar log for details.");
        if (!choices.length) {
            if (!failed) vscode.window.showInformationMessage(`No linked automated test for case #${caseId} in saved source.`);
            return;
        }
        const choice = choices.length === 1 ? choices[0]
            : await vscode.window.showQuickPick(choices, { title: `Automated tests for case #${caseId}` });
        if (!choice || states.get(keyOf(state.folder)) !== state) return;
        try {
            const document = await vscode.workspace.openTextDocument(choice.targetUri);
            if (document.isDirty || choice.targetRange.start.line >= document.lineCount) {
                vscode.window.showWarningMessage("Save the test file and retry navigation against its current source.");
                return;
            }
            await vscode.window.showTextDocument(document, { selection: choice.targetSelectionRange });
        } catch (error) {
            vscode.window.showWarningMessage(`Could not open the linked automated test. ${error.message}`);
        }
    }

    async function testDefinitions(document, position, token) {
        const state = stateFor(document.uri);
        const file = catalogFile(state?.index, document.uri.fsPath);
        if (!file || !matches(document, file)) return [];
        const row = file.cases.find((entry) => entry.identity === "assigned" && entry.comment_range &&
            markerRange(entry.comment_range).contains(position));
        if (!row) return [];
        const version = document.version;
        const root = filesystemPath(state.index.repository_root);
        const providers = discoveryProviders().map(({ command }) => command);
        const { choices } = await findAutomatedTests(root, row.id, providers, token);
        if (token.isCancellationRequested || document.version !== version || stateFor(document.uri) !== state ||
            catalogFile(state.index, document.uri.fsPath)?.cases.find((entry) =>
                entry.id === row.id && entry.identity === "assigned" && entry.comment_range &&
                markerRange(entry.comment_range).contains(position)) === undefined) return [];
        const originSelectionRange = markerRange(row.comment_range);
        return choices.map(({ targetUri, targetRange, targetSelectionRange }) =>
            ({ originSelectionRange, targetUri, targetRange, targetSelectionRange }));
    }

    function treeItems() {
        const state = activeState();
        if (!state) {
            return [...states.values()].flatMap((folderState) => {
                if (folderState.runId) return [];
                const children = catalogItems(folderState);
                if (!children.length) return [];
                const item = new vscode.TreeItem(folderState.folder.name, vscode.TreeItemCollapsibleState.Expanded);
                item.id = keyOf(folderState.folder);
                item.children = children;
                return [item];
            });
        }
        const warnings = [];
        if (state?.problem) {
            const item = new vscode.TreeItem("qar could not refresh");
            item.description = state.problem;
            item.tooltip = state.problem;
            warnings.push(item);
        }
        const snapshot = state?.snapshot;
        if (!snapshot) {
            if (!state.runId) return [...warnings, ...catalogItems(state)];
            return warnings.length ? warnings : [new vscode.TreeItem("Loading run…")];
        }
        const run = snapshot.run;
        const progress = new vscode.TreeItem(`${run.completed}/${run.case_count} executed`);
        progress.description = run.state === "closed" ? "Closed" : "Open";
        const items = [...warnings, progress];
        const binding = new vscode.TreeItem(`Commit: ${run.commit_id?.slice(0, 10) ?? "None"}`);
        binding.tooltip = `Run commit: ${run.commit_id ?? "None"}\nAdvisory repository reference`;
        items.push(binding);
        const filter = state.caseFilter ?? "all";
        const filterLabel = { all: "All cases", automation: "Automated results", manual: "Manual results",
            agent: "Agent results", outside: "Not included in run" }[filter];
        const cases = new vscode.TreeItem(filterLabel, state.caseFilter
            ? vscode.TreeItemCollapsibleState.Expanded : vscode.TreeItemCollapsibleState.Collapsed);
        cases.id = `${run.id}:filter:${filter}`;
        cases.children = () => filterCases(snapshot, filter).map((row) => {
            const item = new vscode.TreeItem(`${row.id ? `#${row.id}` : "Unassigned"} · ${row.label}`);
            item.id = `${run.id}:filter:${filter}:${row.id ?? row.key}`;
            item.description = row.included ? labels[row.result?.status ?? "not_run"] : "Outside run";
            item.tooltip = resultFields(row.result).map(([field, value]) => `${field}: ${value}`).join("\n");
            if (row.id) markExecution(item, state, row.id);
            item.contextValue = !row.id ? "qar.missing" : row.included ? "qar.member" : "qar.outside";
            item.folderKey = keyOf(state.folder);
            item.runId = run.id;
            item.caseId = row.id;
            if (row.location) {
                item.command = { command: "qar.openCase", title: "Open Case",
                    arguments: [item.folderKey, run.id, row.id, row.location] };
                item.assignment = { uri: vscode.Uri.file(row.location.absolute),
                    caseIndex: row.location.caseIndex, sha256: row.location.sha256 };
            }
            return item;
        });
        items.push(cases);
        if (snapshot.excluded.size) {
            const excluded = new vscode.TreeItem("Excluded cases", vscode.TreeItemCollapsibleState.Collapsed);
            excluded.children = [...snapshot.excluded.values()].map((member) => {
                const item = new vscode.TreeItem(`#${member.id} · ${member.label}`);
                item.tooltip = "Include this case again and restore its result";
                markExecution(item, state, member.id);
                if (run.state === "open") {
                    item.command = { command: "qar.includeCase", title: "Re-include Case",
                        arguments: [{ folderKey: keyOf(state.folder), runId: run.id, caseId: member.id }] };
                }
                return item;
            });
            items.push(excluded);
        }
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
        return items;
    }

    function caseItems() {
        const state = activeState();
        if (!state) return [];
        const snapshot = state.snapshot;
        if (!snapshot) {
            const row = !state.runId && editorRow(state);
            if (!row) return [];
            const selected = selectedCaseItem(state, row.id, row.label);
            selected.children = [caseHistoryItem(state, undefined, row.id),
                caseAttributeItem(state, row.id), ...automatedTestItems(state, row.id)];
            return [selected];
        }
        const current = editorCase(state);
        if (!current) return [];
        const run = snapshot.run;
        const { member, target } = current;
        const selected = selectedCaseItem(state, member.id, member.label || "Case");
        selected.children = resultItems(member.result);
        if (run.state === "open" && snapshot.absenceReliable) {
            const actions = member.included === false
                ? [["Include in Run", "qar.includeCase"]]
                : member.result
                ? [["Change Status…", "qar.changeOutcome"], ["Edit Comment…", "qar.editComment"]]
                : [["Record Status…", "qar.recordResult"]];
            if (member.included !== false) actions.push(["Exclude from Run", "qar.excludeCase"]);
            for (const [label, command] of actions) {
                const item = new vscode.TreeItem(label);
                item.iconPath = new vscode.ThemeIcon("edit");
                const argument = command === "qar.includeCase" || command === "qar.excludeCase"
                    ? { folderKey: keyOf(state.folder), runId: run.id, caseId: member.id } : target;
                item.command = { command, title: label, arguments: [argument] };
                selected.children.push(item);
            }
        }
        if (member.included === false) {
            selected.children.unshift(new vscode.TreeItem("Outside active run"));
        }
        selected.children.push(caseHistoryItem(state, run.id, member.id));
        selected.children.push(caseAttributeItem(state, member.id));
        selected.children.push(...automatedTestItems(state, member.id));
        return [selected];
    }

    function matches(document, file) {
        return file.sha256 === fingerprint(document.getText());
    }

    function paint(editor) {
        const document = editor.document;
        const state = stateFor(document.uri);
        const file = state?.runId ? state.snapshot?.files.get(fileKey(document.uri.fsPath))
            : catalogFile(state?.index, document.uri.fsPath);
        if (file && !matches(document, file)) return;
        const byStatus = new Map();
        const hoverOnly = [];
        const linkedMarkers = new Map();
        if (file) {
            for (const row of file.cases) {
                if (row.identity === "assigned" && row.comment_range && state.testLinks.has(row.id)) {
                    linkedMarkers.set(row.comment_range.start.line, markerRange(row.comment_range));
                }
            }
            const rows = file.rows ?? file.cases.map((row) => ({
                range: row.comment_range ?? row.range,
                message: { assigned: `Case #${row.id}`, duplicate: "Duplicate case ID", missing: "Missing case ID",
                    invalid: "Invalid case ID" }[row.identity],
                actions: row.identity === "missing" || row.identity === "duplicate",
            }));
            for (const row of rows) {
                const hoverMessage = new vscode.MarkdownString();
                hoverMessage.appendText(row.message);
                if (linkedMarkers.has(row.range.start.line)) {
                    hoverMessage.appendMarkdown("\n\nLinked automated test. Use **Go to Definition** on the case ID.");
                }
                if (row.actions !== false) {
                    const target = { uri: document.uri.toString(), lineNumber: row.range.start.line + 1,
                        runId: state.runId, sha256: file.sha256 };
                    const query = encodeURIComponent(JSON.stringify([target]));
                    hoverMessage.appendMarkdown(`\n\n[Case actions…](command:qar.caseActions?${query})`);
                    hoverMessage.isTrusted = { enabledCommands: ["qar.caseActions"] };
                }
                const option = { range: markerRange(row.range), hoverMessage };
                hoverOnly.push(option);
                if (!icons.has(row.status)) {
                    continue;
                }
                if (!byStatus.has(row.status)) {
                    byStatus.set(row.status, []);
                }
                // The text decoration owns the hover; sharing it with the gutter repeats its content.
                byStatus.get(row.status).push({ range: option.range });
            }
        }
        for (const [status, icon] of icons) {
            editor.setDecorations(icon, byStatus.get(status) ?? []);
        }
        editor.setDecorations(metadataHover, hoverOnly);
        editor.setDecorations(testLinkHint, [...linkedMarkers.values()]);
    }

    function publishProblems() {
        const nextSignatures = new Map();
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
                const uri = vscode.Uri.file(absolute);
                const key = uri.toString();
                const document = open.get(fileKey(absolute));
                if (document && !matches(document, file)) {
                    if (diagnosticSignatures.has(key)) nextSignatures.set(key, diagnosticSignatures.get(key));
                    continue;
                }
                const signature = JSON.stringify(file.diagnostics);
                nextSignatures.set(key, signature);
                if (diagnosticSignatures.get(key) === signature) continue;
                const diagnostics = file.diagnostics.map((issue) => {
                    const item = new vscode.Diagnostic(markerRange(issue.range), issue.message);
                    item.code = issue.code;
                    item.source = "qar";
                    return item;
                });
                problems.set(document?.uri ?? uri, diagnostics);
            }
        }
        for (const key of diagnosticSignatures.keys()) {
            if (!nextSignatures.has(key)) problems.delete(vscode.Uri.parse(key));
        }
        diagnosticSignatures = nextSignatures;
    }

    function outcomeLenses(document) {
        const snapshot = stateFor(document.uri)?.snapshot;
        const file = snapshot?.files.get(fileKey(document.uri.fsPath));
        const key = document.uri.toString();
        if (snapshot?.run.state !== "open" || !file) {
            lensCache.delete(key);
            return [];
        }
        if (!matches(document, file)) {
            const cached = lensCache.get(key);
            return cached?.runId === snapshot.run.id && cached.version === document.version ? cached.lenses : [];
        }
        if (!snapshot.absenceReliable) { lensCache.delete(key); return []; }
        const lenses = file.cases.filter((row) =>
            row.identity === "assigned" && snapshot.members.get(row.id)?.result === null,
        ).flatMap((row) => {
            const target = { uri: document.uri, lineNumber: row.range.start.line + 1, caseId: row.id, runId: snapshot.run.id };
            const range = markerRange(row.range);
            return [
                new vscode.CodeLens(range, { title: "✓ Pass", command: "qar.quickPass", arguments: [target] }),
                new vscode.CodeLens(range, { title: "✗ Fail", command: "qar.quickFail", arguments: [target] }),
            ];
        });
        lensCache.set(key, { runId: snapshot.run.id, version: document.version, lenses });
        return lenses;
    }

    function publishTestLinks(state, links) {
        if (state.testLinks.size === links.size && [...links].every((id) => state.testLinks.has(id))) return;
        state.testLinks = links;
        changed.fire(undefined);
        for (const editor of vscode.window.visibleTextEditors) {
            if (stateFor(editor.document.uri) === state) paint(editor);
        }
    }

    async function readTestLinks(state, signal) {
        const { linkRoot: repositoryRoot, indexProviders } = state;
        const found = await Promise.allSettled([...new Set(indexProviders.map(({ indexCommand }) => indexCommand))]
            .map((command) => vscode.commands.executeCommand(command, { repositoryRoot })));
        if (signal.aborted) return;
        const linked = new Set();
        for (const result of found) {
            if (result.status === "rejected" || !Array.isArray(result.value)) {
                logs.warn(`Automated test index failed: ${result.reason?.message ?? "Invalid provider response"}`);
                continue;
            }
            for (const target of result.value) {
                if (!testTarget(target) || typeof target.case_id !== "string" ||
                    !/^[1-9][0-9]*$/.test(target.case_id)) continue;
                linked.add(target.case_id);
            }
        }
        publishTestLinks(state, linked);
    }

    function watchTestLinks(state) {
        const root = state.index && filesystemPath(state.index.repository_root);
        const providers = root && state.index.files.some((file) => file.cases.length)
            ? discoveryProviders().filter(({ indexCommand }) => indexCommand) : [];
        const signature = JSON.stringify([root, providers]);
        if (signature === state.linkSignature) return;
        state.linkSignature = signature;
        state.linkRoot = root;
        state.indexProviders = providers;
        state.linkRefresh.cancel();
        state.linkWatchers.forEach((watcher) => watcher.dispose());
        publishTestLinks(state, new Set());
        state.linkWatchers = [...new Set(providers.flatMap(({ watch }) => watch))].map((glob) => {
            const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(root), glob));
            const invalidate = () => {
                state.linkRefresh.cancel();
                publishTestLinks(state, new Set());
                state.linkRefresh.schedule();
            };
            watcher.onDidCreate(invalidate);
            watcher.onDidChange(invalidate);
            watcher.onDidDelete(invalidate);
            return watcher;
        });
        if (providers.length) void state.linkRefresh.refresh();
    }

    function render(restoreFolder) {
        if (disposed) {
            return;
        }
        const state = activeState();
        const run = state?.snapshot?.run;
        testing.sync(states, restoreFolder);
        tree.description = run ? run.name || run.id.slice(0, 8) : undefined;
        void vscode.commands.executeCommand("setContext", "qar.runActive", !!state?.runId);
        void vscode.commands.executeCommand("setContext", "qar.runOpen", run?.state === "open");
        void vscode.commands.executeCommand("setContext", "qar.runClosed", run?.state === "closed");
        changed.fire(undefined);
        const signature = JSON.stringify([...states].map(([key, state]) => [key, state.snapshot?.run,
            state.snapshot?.absenceReliable, [...(state.snapshot?.files.values() ?? [])].map((file) =>
                [file.absolute, file.cases.map((row) => [row.id, row.identity, row.range,
                    state.snapshot.members.get(row.id)?.result === null])])]));
        if (signature !== lensSignature) {
            lensSignature = signature;
            lensesChanged.fire(undefined);
        }
        vscode.window.visibleTextEditors.forEach(paint);
        publishProblems();
    }

    function schedule(state, source) {
        if (!disposed) state?.refresh.schedule(source);
    }

    function catalogChanged(state) {
        state.catalogVersion += 1;
        schedule(state, true);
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
                event(() => source ? catalogChanged(state) : schedule(state, false));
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

    function refresh(state, source = false) {
        if (!disposed) return state?.refresh.refresh(source);
    }

    async function refreshOnce(state, { source, signal }) {
        source ||= !state.index;
        const restoreStatuses = state.restoreStatuses;
        state.restoreStatuses = false;
        let retrySource = false;
        const runId = state.runId;
        try {
            let index = state.index;
            let catalogProblem;
            if (source) {
                try {
                    index = (await readIndex(state, signal)).index;
                } catch (error) {
                    index = undefined;
                    catalogProblem = error.message;
                    retrySource = true;
                }
            }
            if (signal.aborted) return;
            state.index = index;
            if (index) watch(state);
            if (source) watchTestLinks(state);
            const run = runId && await call(state, ["run", "view", runId],
                signal, index ? visibleIds(index) : []);
            let attributes;
            let attributeProblem;
            if (index?.files.some((file) => file.cases.length)) {
                try {
                    ({ cases: attributes } = await call(state, ["case", "attributes"], signal));
                } catch (error) {
                    attributeProblem = error.message;
                }
            }
            if (signal.aborted) return;
            const positions = index ?? {
                repository_root: state.folder.uri.fsPath, managed_directory: "",
                files: [], absence_reliable: false,
            };
            state.snapshot = run ? workspaceModel(positions, run) : undefined;
            state.problem = catalogProblem;
            state.attributes = attributes;
            state.attributeProblem = attributeProblem;
        } catch (error) {
            if (signal.aborted) return;
            state.snapshot = undefined;
            state.problem = error.message;
            retrySource ||= source;
        }
        render(restoreStatuses && state.snapshot ? keyOf(state.folder) : undefined);
        return retrySource;
    }

    async function select(state, id) {
        state.refresh.cancel();
        state.restoreStatuses = false;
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
        if (state.runId === id) {
            await refresh(state, true);
        }
    }

    async function runCommand(action, uri) {
        const state = uri?.scheme === "file" ? stateFor(uri) : await chooseState();
        if (!state) {
            return;
        }
        try {
            if (action === "refresh" || action === "validate") {
                if (action === "refresh" && state.runId) state.restoreStatuses = true;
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
            } else if (action === "close" || action === "close-export") {
                await closeRun(state, action === "close-export");
            } else if (action === "export") {
                if (state.snapshot?.run.state === "closed") await exportRun(state, state.snapshot.run);
            } else if (action === "bind") {
                await bindRun(state);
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

    function runStoragePath(state) {
        return path.join(state.snapshot?.root ?? state.folder.uri.fsPath, ".qar", "runs.db");
    }

    function unsavedInCheckout(state) {
        const root = state.snapshot?.root ?? state.folder.uri.fsPath;
        return vscode.workspace.textDocuments.filter((document) =>
            document.uri.scheme === "file" && document.isDirty && inside(root, document.uri.fsPath)).length;
    }

    async function exportRun(state, run) {
        const index = state.index;
        const root = index ? filesystemPath(index.repository_root) : state.snapshot?.root ?? state.folder.uri.fsPath;
        const directory = index?.archive_directory ?? "";
        const destination = await vscode.window.showSaveDialog({
            title: "Export closed qar run", saveLabel: "Export",
            defaultUri: vscode.Uri.file(path.join(root, directory, exportFilename(run))),
            filters: { JSON: ["json"] },
        });
        if (!destination) return;
        if (destination.scheme !== "file" || states.get(keyOf(state.folder)) !== state) {
            throw new Error("Export requires an open local checkout and a local destination.");
        }
        try {
            await call(state, ["run", "export", run.id, "--out", destination.fsPath]);
        } catch (error) {
            throw new Error(`The closed run is saved in ${runStoragePath(state)}. Export failed. ${error.message}`);
        }
        const action = await vscode.window.showInformationMessage(`Run exported to ${destination.fsPath}`, "Open JSON");
        if (action === "Open JSON") await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(destination));
    }

    async function bindRun(state) {
        const id = state.runId;
        if (!id) return;
        const status = await call(state, ["run", "inspect-git", id]);
        if (status.run.state !== "open") return;
        if (!closeAdvice(status, unsavedInCheckout(state)).canBind) {
            vscode.window.showInformationMessage("Binding requires a clean checkout, saved editor documents and a different current HEAD commit.");
            return;
        }
        const confirm = await vscode.window.showWarningMessage(`Bind this run to ${status.head.slice(0, 10)}?`,
            { modal: true, detail: "This replaces the run's commit reference and retains execution results. It does not prove which wording was executed." },
            "Bind Commit");
        if (confirm !== "Bind Commit" || state.runId !== id || states.get(keyOf(state.folder)) !== state) return;
        if (unsavedInCheckout(state)) throw new Error("Save editor documents before binding a commit.");
        try { await call(state, ["run", "bind-commit", id, "--commit", status.head,
            "--expected-binding-revision", status.run.binding_revision]); }
        finally { await refresh(state); }
    }

    async function closeRun(state, exportAfter) {
        const id = state.runId;
        if (!id) return;
        let status = await call(state, ["run", "inspect-git", id]);
        if (status.run.state !== "open") return;
        const unsaved = unsavedInCheckout(state);
        const advice = closeAdvice(status, unsaved);
        const details = [...advice.warnings];
        if (status.excluded_cases) details.push(`${status.excluded_cases} excluded case(s) and their results will be permanently removed from this run.`);
        details.push(`Included cases and results will be frozen in ${runStoragePath(state)}.`);
        if (exportAfter) details.push("A Save dialog will follow. Cancelling export leaves the run closed and saved.");
        const closeLabel = advice.warnings.length ? "Close Anyway" : "Close Run";
        const bindLabel = status.run.commit_id ? "Update Binding and Close" : "Bind Commit and Close";
        const confirm = await vscode.window.showWarningMessage(`Close ${status.run.name || id}?`,
            { modal: true, detail: details.join("\n\n") }, ...(advice.canBind ? [bindLabel, closeLabel] : [closeLabel]));
        if (!confirm || state.runId !== id || states.get(keyOf(state.folder)) !== state) return;
        if (unsavedInCheckout(state) !== unsaved) {
            throw new Error("Editor documents changed during confirmation. Review Close Run again.");
        }
        if (confirm === bindLabel) {
            await call(state, ["run", "bind-commit", id, "--commit", status.head,
                "--expected-binding-revision", status.run.binding_revision]);
            status = await call(state, ["run", "inspect-git", id]);
            if (status.dirty !== false || status.head !== status.run.commit_id || status.git_error) {
                throw new Error("The checkout changed after binding. Review Close Run again.");
            }
        }
        const latest = await call(state, ["run", "inspect-git", id]);
        if (latest.run.binding_revision !== status.run.binding_revision || latest.head !== status.head ||
            latest.dirty !== status.dirty || latest.git_error !== status.git_error || latest.excluded_cases !== status.excluded_cases ||
            unsavedInCheckout(state) !== unsaved) {
            throw new Error("The run or checkout changed during confirmation. Review Close Run again.");
        }
        if (state.runId !== id || states.get(keyOf(state.folder)) !== state) return;
        let closed;
        try { closed = await call(state, ["run", "close", id,
            "--expected-binding-revision", status.run.binding_revision]); }
        finally { await refresh(state); }
        if (exportAfter) await exportRun(state, closed);
        else {
            const action = await vscode.window.showInformationMessage(`Run closed and saved in ${runStoragePath(state)}.`, "Export JSON…");
            if (action === "Export JSON…") await exportRun(state, closed);
        }
    }

    async function changeMembership(include, target) {
        const state = target?.folderKey ? states.get(target.folderKey) :
            target?.uri ? stateFor(target.uri) : await chooseState();
        const snapshot = state?.snapshot;
        if (snapshot?.run.state !== "open" || (target?.runId && target.runId !== snapshot.run.id)) {
            vscode.window.showInformationMessage("Select an open qar run before changing its membership.");
            return;
        }
        const runId = snapshot.run.id;
        const targetFile = target?.uri && snapshot.files.get(fileKey(target.uri.fsPath));
        const targetRow = targetFile?.cases.find((row) =>
            row.identity === "assigned" && row.range.start.line === target.lineNumber - 1);
        let caseId = target?.caseId ?? (target?.uri ? targetRow?.id : editorCase(state)?.member.id);
        try {
            if (!caseId) {
                const candidates = include ? snapshot.excluded : snapshot.members;
                const choice = await vscode.window.showQuickPick([...candidates.values()].map((member) => ({
                    label: `#${member.id} · ${member.label}`, id: member.id,
                })), { placeHolder: include ? "Re-include a case" : "Exclude a case from the run" });
                if (!choice) return;
                caseId = choice.id;
            }
            if (include && !snapshot.members.has(caseId) && !snapshot.excluded.has(caseId)) {
                const { disk, index, root } = await readIndex(state);
                const file = target?.uri ?? vscode.window.activeTextEditor?.document.uri;
                if (!file || !savedCase(disk, root, fileKey(file.fsPath), caseId) ||
                    !savedCase(index, root, fileKey(file.fsPath), caseId)) {
                    throw new Error("Save the case with a unique ID before including it.");
                }
            }
            if (state.runId !== runId || states.get(keyOf(state.folder)) !== state) return;
            await call(state, ["run", include ? "include" : "exclude", runId, caseId]);
        } catch (error) {
            vscode.window.showErrorMessage(error.message);
        } finally {
            await refresh(state, true);
        }
    }

    async function chooseCaseFilter() {
        const state = await chooseState();
        if (!state) return;
        const selection = state.selection;
        const current = () => states.get(keyOf(state.folder)) === state && state.selection === selection;
        if (!state.runId) {
            const choice = await vscode.window.showQuickPick(
                catalogTypes.map(([value, label]) => ({ value, label, picked: state.hiddenCatalogTypes?.has(value) })),
            { title: "Hide catalog case types", canPickMany: true });
            if (choice && current()) {
                state.hiddenCatalogTypes = new Set(choice.map(({ value }) => value));
                changed.fire(undefined);
            }
            return;
        }
        if (!state.snapshot) return;
        const choice = await vscode.window.showQuickPick([
            ["all", "All cases"], ["automation", "Automated results"], ["manual", "Manual results"],
            ["agent", "Agent results"], ["outside", "Not included in run"],
        ].map(([value, label]) => ({ value, label })), { title: "Filter qar cases" });
        if (choice && current()) {
            state.caseFilter = choice.value;
            changed.fire(undefined);
        }
    }

    async function openCase(folderKey, runId, id, location) {
        const state = states.get(folderKey);
        if (!state || state.runId !== runId) return;
        await refresh(state, true);
        if (state.runId !== runId) return;
        const snapshot = state.snapshot;
        for (const file of snapshot?.files.values() ?? []) {
            const row = file.cases.find((row) => id ? row.id === id && row.identity === "assigned"
                : row.identity === "missing" && row.case_index === location?.caseIndex &&
                  fileKey(file.absolute) === fileKey(location.absolute) && file.sha256 === location.sha256);
            if (!row) continue;
            const document = await vscode.workspace.openTextDocument(vscode.Uri.file(file.absolute));
            const range = markerRange(row.comment_range ?? row.range);
            await vscode.window.showTextDocument(document, { selection: range });
            return;
        }
    }

    async function openCatalogCase(folderKey, relativePath, caseIndex, sha256) {
        const state = states.get(folderKey);
        if (!state || state.runId) return;
        const selection = state.selection;
        await refresh(state, true);
        if (states.get(folderKey) !== state || state.selection !== selection) return;
        const index = state.index;
        const file = index?.files.find((entry) => entry.path === relativePath && entry.sha256 === sha256);
        const row = file?.cases.find((entry) => entry.case_index === caseIndex);
        if (row) {
            const absolute = path.join(filesystemPath(index.repository_root), index.managed_directory, ...file.path.split("/"));
            try {
                const document = await vscode.workspace.openTextDocument(vscode.Uri.file(absolute));
                if (states.get(folderKey) !== state || state.selection !== selection) return;
                if (matches(document, file)) {
                    await vscode.window.showTextDocument(document, { selection: markerRange(row.range) });
                    return;
                }
            } catch (error) {
                vscode.window.showWarningMessage(error.message);
                return;
            }
        }
        vscode.window.showWarningMessage("The checklist changed. Select the case again from the refreshed qar view.");
    }

    async function caseActionsFor(document, range, token) {
        const state = stateFor(document.uri);
        if (!state) return [];
        let file = catalogFile(state.index, document.uri.fsPath);
        if (!file || !matches(document, file)) {
            try { file = catalogFile((await readIndex(state)).index, document.uri.fsPath); }
            catch { return []; }
        }
        if (token.isCancellationRequested || !file || !matches(document, file)) return [];
        const row = file.cases.find((row) => markerRange(row.comment_range ?? row.range).intersection(range));
        if (!row) return [];
        const actions = [];
        const add = (title, command, argument) => {
            const action = new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix);
            action.command = { command, title, arguments: [argument] };
            actions.push(action);
        };
        if (row.identity === "missing" || row.identity === "duplicate") {
            add(row.identity === "duplicate" ? "Assign a new ID to this copy" : "Assign ID to this case", "qar.assignCaseId",
                { uri: document.uri, caseIndex: row.case_index, sha256: file.sha256, reassign: row.identity === "duplicate" });
        }
        const snapshot = state.snapshot;
        if (row.identity !== "assigned" || snapshot?.run.state !== "open" || !snapshot.absenceReliable) return actions;
        const target = { uri: document.uri, lineNumber: row.range.start.line + 1, caseId: row.id, runId: snapshot.run.id };
        const member = snapshot.members.get(row.id);
        if (!member) {
            add("Include in Run", "qar.includeCase", target);
        } else {
            if (!member.result) {
                add("Pass", "qar.quickPass", target);
                add("Fail", "qar.quickFail", target);
                add("Record Result…", "qar.recordResult", target);
            } else {
                add("Change Status…", "qar.changeOutcome", target);
                add("Edit Comment…", "qar.editComment", target);
            }
            add("Exclude from Run", "qar.excludeCase", target);
        }
        return actions;
    }

    async function chooseCaseActions(target) {
        try {
            const uri = vscode.Uri.parse(target.uri);
            const document = await vscode.workspace.openTextDocument(uri);
            if (stateFor(uri)?.runId !== target.runId || fingerprint(document.getText()) !== target.sha256) {
                vscode.window.showInformationMessage("The case or active run changed. Open the current comment's actions again.");
                return;
            }
            const line = target.lineNumber - 1;
            if (line < 0 || line >= document.lineCount) return;
            const actions = await caseActionsFor(document, document.lineAt(line).range, { isCancellationRequested: false });
            const choice = await vscode.window.showQuickPick(actions.map((action) => ({
                label: action.title, command: action.command,
            })), { title: "qar case actions" });
            if (choice) await vscode.commands.executeCommand(choice.command.command, ...choice.command.arguments);
        } catch (error) { vscode.window.showErrorMessage(error.message); }
    }

    async function assignCaseId(target) {
        const uri = target?.uri ?? vscode.window.activeTextEditor?.document.uri;
        const state = stateFor(uri);
        if (!state) return;
        try {
            const { disk, root } = await readIndex(state);
            const file = disk.files.find((file) =>
                fileKey(path.join(root, ...file.path.split("/"))) === fileKey(uri.fsPath));
            if (!file || (target?.sha256 && file.sha256 !== target.sha256)) {
                throw new Error("The selected case changed. Request its quick fix again.");
            }
            const caseIndex = target?.caseIndex ?? file.cases.find((row) =>
                row.identity === "missing" && row.range.start.line === vscode.window.activeTextEditor?.selection.active.line)?.case_index;
            if (caseIndex === undefined) throw new Error("Place the cursor on a case that needs an ID.");
            if (vscode.workspace.textDocuments.some((document) => document.uri.scheme === "file" && document.isDirty &&
                (inside(root, document.uri.fsPath) ||
                    fileKey(document.uri.fsPath) === fileKey(path.join(filesystemPath(disk.repository_root), "qar.toml"))))) {
                throw new Error("Save the managed Markdown files and qar.toml before assigning an ID.");
            }
            await call(state, ["fix", "--file", file.path, "--case-index", String(caseIndex),
                "--expected-hash", file.sha256, ...(target?.reassign ? ["--reassign-duplicate"] : [])]);
            vscode.window.showInformationMessage("Assigned an ID to the selected case.");
        } catch (error) {
            logs.error(`Single-case ID assignment failed: ${error.message}`);
            vscode.window.showErrorMessage(error.message);
        } finally { await refresh(state, true); }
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
        if (expectedRun && expectedRun !== activeRun) {
            vscode.window.showWarningMessage("The active run changed. The result was not saved. Review the current run and try again.");
            return;
        }

        const line = contextual ? editorContext.lineNumber - 1 : editor.selection.active.line;
        const version = document.version;
        const executable = vscode.workspace.getConfiguration("qar").get("executablePath");
        const selection = state.selection;
        const sameRun = () => !disposed && states.get(keyOf(state.folder)) === state && state.selection === selection;
        let checkedVersion;
        const sameTarget = () => !token?.isCancellationRequested && sameRun() && vscode.window.visibleTextEditors.includes(editor) &&
            (contextual || (vscode.window.activeTextEditor === editor && editor.selection.active.line === line)) &&
            document.version === version && (checkedVersion === undefined || state.catalogVersion === checkedVersion) &&
            vscode.workspace.getConfiguration("qar").get("executablePath") === executable;
        let attempted = false;
        let draft;
        recording = true;
        try {
            let target;
            const file = fileKey(document.uri.fsPath);
            const sha256 = fingerprint(document.getText());
            const read = (args, input) => loggedInvoke(executable, state.folder.uri.fsPath, args, undefined, input, bundled);
            const callForTarget = async (args) => {
                if (args[0] !== "catalog") {
                    return read(args);
                }
                checkedVersion = state.catalogVersion;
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
                ensureCurrent(() => !!location && sameTarget());
                const observed = await read(["run", "cases", activeRun, "--id", nativeCase.id]);
                ensureCurrent(sameTarget);
                observedModel = workspaceModel(state.index, observed);
                action = observedModel.members.get(nativeCase.id)?.result ? "outcome" : "first";
            }
            if (action === "comment" || action === "outcome") {
                if (!nativeCase) {
                    const initial = captureExistingTarget(observedModel, file, line, sha256);
                    ensureCurrent(() => !expectedCase || initial.caseId === expectedCase);
                    const observed = await read(["run", "cases", activeRun, "--id", initial.caseId]);
                    ensureCurrent(sameTarget);
                    observedModel = workspaceModel(state.index, observed);
                }
                ensureCurrent(sameTarget);
                target = captureExistingTarget(observedModel, file, line, sha256);
                ensureCurrent(() => !expectedCase || target.caseId === expectedCase);
                const prefix = `${keyOf(state.folder)}:${target.runId}:${target.caseId}:`;
                let key = prefix + action;
                let choice = await chooseEdit(target, action, drafts.get(key), token, !!nativeCase);
                if (choice?.comment) {
                    ensureCurrent(sameTarget);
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
                ensureCurrent(sameTarget);
                attempted = true;
                if (await editExistingResult(callForTarget, target, draft, sameTarget)) {
                    drafts.delete(key);
                }
            } else {
                target = captureTarget(observedModel, file, line, sha256);
                ensureCurrent(() => !expectedCase || target.caseId === expectedCase);
                if (editorContext?.caseId) editor.selection = new vscode.Selection(line, 0, line, 0);
                let status = { pass: "passed", fail: "failed" }[action];
                if (!status) {
                    status = (await vscode.window.showQuickPick(outcomeOptions, {
                        placeHolder: `Record a result for case ${target.caseId}`,
                    }, token))?.status;
                }
                if (status) {
                    ensureCurrent(sameTarget);
                    attempted = true;
                    await recordFirstResult(callForTarget, target, status, sameTarget);
                }
            }
        } catch (error) {
            if (error.code === "action_cancelled" && !disposed) {
                vscode.window.showWarningMessage(error.message + (draft ? " Your draft is retained for review." : ""));
            } else if (sameRun()) {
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
        state.refresh.dispose();
        state.linkRefresh.dispose();
        state.linkWatchers.forEach((watcher) => watcher.dispose());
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
                const state = { folder, runId: saved[key], watchers: [], selection: 0, catalogVersion: 0,
                    linkWatchers: [], testLinks: new Set() };
                state.refresh = createRefreshScheduler({
                    run: (request) => refreshOnce(state, request),
                    onError: (error) => logs.error(`Refresh failed: ${error.message}`),
                });
                state.linkRefresh = createRefreshScheduler({
                    run: ({ signal }) => readTestLinks(state, signal),
                    onError: (error) => logs.warn(`Automated test index failed: ${error.message}`),
                });
                states.set(key, state);
                void refresh(state, true);
            }
        }
        render();
    }

    function editorChanged(document) {
        const state = stateFor(document.uri);
        if (state && isCatalogDocument(state.index, document.fileName)) {
            catalogChanged(state);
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
    }, benchmarkStatuses && ((outcomes) => benchmarkStatuses.fire(outcomes)));

    const timer = setInterval(() => {
        for (const state of states.values()) {
            if (state.runId && !state.refresh.pending && (!state.snapshot || state.snapshot.run.state === "open")) {
                void refresh(state);
            }
        }
    }, 3500);

    context.subscriptions.push(
        logs, changed, lensesChanged, problems, tree, caseTree, metadataHover, testLinkHint, ...icons.values(),
        vscode.languages.registerCodeLensProvider({ scheme: "file", language: "markdown" }, {
            onDidChangeCodeLenses: lensesChanged.event,
            provideCodeLenses: outcomeLenses,
        }),
        vscode.languages.registerDefinitionProvider({ scheme: "file", language: "markdown" }, {
            provideDefinition: testDefinitions,
        }),
        vscode.languages.registerCodeActionsProvider({ scheme: "file", language: "markdown" }, {
            async provideCodeActions(document, range, context, token) {
                return caseActionsFor(document, range, token);
            },
        }, { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }),
        { dispose() { disposed = true; testing.dispose(); clearInterval(timer); states.forEach(stop); } },
        ...Object.entries({
            pickRun: "pick", refresh: "refresh", clearRun: "deactivate", startRun: "start",
            closeRun: "close", closeAndExport: "close-export", exportRun: "export", bindCommit: "bind",
            assignIds: "fix", validateCatalog: "validate",
        }).map(([name, action]) => vscode.commands.registerCommand(`qar.${name}`, (uri) => runCommand(action, uri))),
        ...Object.entries({ quickPass: "pass", quickFail: "fail", recordResult: "first", editComment: "comment", changeOutcome: "outcome" })
            .map(([name, action]) => vscode.commands.registerCommand(`qar.${name}`, (context) => updateResult(action, context))),
        vscode.commands.registerCommand("qar.revealCase", revealCase),
        vscode.commands.registerCommand("qar.loadCaseHistory", loadCaseHistory),
        vscode.commands.registerCommand("qar.setCaseAttribute", setCaseAttribute),
        vscode.commands.registerCommand("qar.includeCase", (target) => changeMembership(true, target)),
        vscode.commands.registerCommand("qar.excludeCase", (target) => changeMembership(false, target)),
        vscode.commands.registerCommand("qar.assignCaseId", (target) => assignCaseId(target?.assignment ?? target)),
        vscode.commands.registerCommand("qar.caseActions", chooseCaseActions),
        vscode.commands.registerCommand("qar.filterCases", chooseCaseFilter),
        vscode.commands.registerCommand("qar.openCase", openCase),
        vscode.commands.registerCommand("qar.openCatalogCase", openCatalogCase),
        vscode.commands.registerCommand("qar.openAutomatedTest", openAutomatedTest),
        vscode.commands.registerCommand("qar.showLog", () => logs.show(true)),
        vscode.commands.registerCommand("qar.nextOutstanding", () => navigate(1)),
        vscode.commands.registerCommand("qar.previousOutstanding", () => navigate(-1)),
        vscode.workspace.onDidChangeWorkspaceFolders(syncFolders),
        vscode.extensions.onDidChange(() => states.forEach(watchTestLinks)),
        vscode.workspace.onDidChangeConfiguration((event) => {
            if (event.affectsConfiguration("qar.executablePath")) {
                for (const state of states.values()) {
                    if (state.refresh.active) {
                        state.refresh.cancel();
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
                states.forEach((state) => state.linkRefresh.schedule());
            }
        }),
        vscode.workspace.onDidChangeTextDocument(({ document, contentChanges }) => {
            if (contentChanges.length) {
                const cached = lensCache.get(document.uri.toString());
                if (cached) {
                    cached.lenses = cached.lenses.flatMap((lens) => {
                        const range = rebaseRange(lens.range, contentChanges);
                        return range ? [new vscode.CodeLens(markerRange(range), lens.command)] : [];
                    });
                    cached.version = document.version;
                }
                editorChanged(document);
                for (const editor of vscode.window.visibleTextEditors) {
                    if (editor.document === document) {
                        paint(editor);
                    }
                }
            }
        }),
        vscode.workspace.onDidSaveTextDocument(editorChanged),
        vscode.workspace.onDidCloseTextDocument((document) => {
            lensCache.delete(document.uri.toString());
            editorChanged(document);
        }),
    );
    syncFolders();
    if (benchmarkStatuses) {
        context.subscriptions.push(benchmarkStatuses);
        return {
            onStatusPublished: benchmarkStatuses.event,
            selectRun(id) { return select(activeState(), id); },
        };
    }
}

module.exports = { activate };
