const path = require("node:path");
const vscode = require("vscode");
const { invoke } = require("./cli");
const { labels, fingerprint, fileKey, workspaceModel } = require("./model");
const { captureTarget, recordFirstResult } = require("./record");

const outcomeOptions = ["passed", "failed", "skipped", "blocked"].map((status) => ({
    label: labels[status], status,
}));

function markerRange(range) {
    return new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character);
}

function activate(context) {
    const changed = new vscode.EventEmitter();
    const problems = vscode.languages.createDiagnosticCollection("qar");
    const icons = new Map(Object.keys(labels).map((status) => [
        status,
        vscode.window.createTextEditorDecorationType({
            gutterIconPath: vscode.Uri.joinPath(context.extensionUri, "icons", `${status}.png`),
            gutterIconSize: "contain",
        }),
    ]));
    let selected;
    let snapshot;
    let problem;
    let request;
    let recording = false;
    let disposed = false;

    const activeFolder = () => {
        const folders = vscode.workspace.workspaceFolders ?? [];
        return folders.length === 1 && folders[0].uri.scheme === "file" && !vscode.env.remoteName
            ? folders[0].uri : undefined;
    };
    const call = (folder, args, signal) => invoke(
        vscode.workspace.getConfiguration("qar").get("executablePath"),
        folder.fsPath,
        args,
        signal,
    );
    const tree = vscode.window.createTreeView("qar.run", {
        treeDataProvider: {
            onDidChangeTreeData: changed.event,
            getTreeItem: (item) => item,
            getChildren: (item) => item ? item.children : treeItems(),
        },
    });

    function treeItems() {
        if (problem) {
            const item = new vscode.TreeItem("qar could not refresh");
            item.description = problem;
            item.tooltip = problem;
            return [item];
        }
        if (!snapshot) {
            return selected ? [new vscode.TreeItem("Loading run…")] : [];
        }
        const run = snapshot.run;
        const progress = new vscode.TreeItem(`${run.completed}/${run.case_count} executed`);
        progress.description = run.state === "closed" ? "Closed" : "Open";
        const counts = Object.entries(run.counts).map(([status, count]) => {
            const item = new vscode.TreeItem(labels[status]);
            item.description = String(count);
            return item;
        });
        const items = [progress, ...counts];
        for (const [label, members] of [["Orphaned", snapshot.orphaned], ["Unresolved", snapshot.unresolved]]) {
            if (members.length > 0) {
                const group = new vscode.TreeItem(label, vscode.TreeItemCollapsibleState.Collapsed);
                group.description = String(members.length);
                group.children = members.map((member) => {
                    const item = new vscode.TreeItem(member.label || `Case ${member.id}`);
                    item.description = `#${member.id} · ${labels[member.result?.status ?? "not_run"]}`;
                    item.tooltip = member.original_path;
                    return item;
                });
                items.push(group);
            }
        }
        return items;
    }

    function matches(document, file) {
        return !document.isDirty && file.sha256 === fingerprint(document.getText());
    }

    function paint(editor) {
        const document = editor.document;
        const file = document.uri.scheme === "file" ? snapshot?.files.get(fileKey(document.uri.fsPath)) : undefined;
        const byStatus = new Map();
        if (file && matches(document, file)) {
            for (const row of file.rows) {
                if (!byStatus.has(row.status)) {
                    byStatus.set(row.status, []);
                }
                byStatus.get(row.status).push({ range: markerRange(row.range), hoverMessage: row.message });
            }
        }
        for (const [status, icon] of icons) {
            editor.setDecorations(icon, byStatus.get(status) ?? []);
        }
    }

    function publishFileProblems(file, document) {
        const uri = document?.uri ?? vscode.Uri.file(file.absolute);
        if (document && !matches(document, file)) {
            problems.delete(uri);
            return;
        }
        const entries = file.diagnostics.map((issue) => {
            const diagnostic = new vscode.Diagnostic(markerRange(issue.range), issue.message);
            diagnostic.code = issue.code;
            diagnostic.source = "qar";
            return diagnostic;
        });
        problems.set(uri, entries);
    }

    function publishProblems() {
        problems.clear();
        if (!snapshot) {
            return;
        }
        const open = new Map(vscode.workspace.textDocuments
            .filter((document) => document.uri.scheme === "file")
            .map((document) => [fileKey(document.uri.fsPath), document]));
        for (const [key, file] of snapshot.files) {
            if (file.diagnostics.length > 0) {
                publishFileProblems(file, open.get(key));
            }
        }
    }

    function render() {
        tree.description = snapshot ? snapshot.run.name || snapshot.run.id.slice(0, 8) : undefined;
        changed.fire(undefined);
        for (const editor of vscode.window.visibleTextEditors) {
            paint(editor);
        }
        publishProblems();
    }

    async function refresh() {
        request?.abort();
        const folder = activeFolder();
        if (!folder || !selected || selected.folder !== folder.toString()) {
            return;
        }
        const controller = new AbortController();
        request = controller;
        const runId = selected.id;
        try {
            const [index, run] = await Promise.all([
                call(folder, ["catalog", "index"], controller.signal),
                call(folder, ["run", "cases", runId], controller.signal),
            ]);
            if (request === controller && !disposed) {
                snapshot = workspaceModel(index, run);
                problem = undefined;
                render();
            }
        } catch (error) {
            if (request === controller && !controller.signal.aborted && !disposed) {
                controller.abort();
                snapshot = undefined;
                problem = error.message;
                render();
            }
        }
    }

    async function select(run) {
        request?.abort();
        request = undefined;
        selected = run;
        snapshot = undefined;
        problem = undefined;
        await vscode.commands.executeCommand("setContext", "qar.runActive", !!run);
        render();
        await context.workspaceState.update("qar.activeRun", run);
        if (run) {
            await refresh();
        }
    }

    async function pickRun() {
        const folder = activeFolder();
        if (!folder) {
            vscode.window.showInformationMessage("Open one local Git checkout in VS Code to select a qar run.");
            return;
        }
        try {
            const data = await call(folder, ["run", "list"]);
            if (data.runs.length === 0) {
                vscode.window.showInformationMessage("No qar runs yet. Create one with qar run create.");
                return;
            }
            const choices = data.runs.map((run) => ({
                label: run.name || "Unnamed run",
                description: `${run.completed}/${run.case_count} · ${run.state}`,
                detail: `${run.created_at} · ${run.id}`,
                run,
            }));
            const choice = await vscode.window.showQuickPick(choices, {
                placeHolder: "Select an existing qar run",
                matchOnDescription: true,
                matchOnDetail: true,
            });
            if (choice && activeFolder()?.toString() === folder.toString()) {
                await select({ folder: folder.toString(), id: choice.run.id });
            }
        } catch (error) {
            vscode.window.showErrorMessage(error.message);
        }
    }

    async function recordResult(quickPass) {
        if (recording) {
            return;
        }
        const editor = vscode.window.activeTextEditor;
        const document = editor?.document;
        const activeRun = selected;
        const folder = activeFolder();
        if (!snapshot || !activeRun || folder?.toString() !== activeRun.folder) {
            vscode.window.showInformationMessage("Select a qar run and wait for it to load.");
            return;
        }
        if (document?.uri.scheme !== "file" || document.isDirty) {
            vscode.window.showInformationMessage("Open a saved Markdown checklist and place the cursor on a case row.");
            return;
        }

        const line = editor.selection.active.line;
        const version = document.version;
        const executable = vscode.workspace.getConfiguration("qar").get("executablePath");
        const sameRun = () => !disposed && selected === activeRun && activeFolder()?.toString() === activeRun.folder;
        const sameTarget = () => sameRun() && vscode.window.activeTextEditor === editor &&
            editor.selection.active.line === line && document.version === version && !document.isDirty &&
            vscode.workspace.getConfiguration("qar").get("executablePath") === executable;
        let attempted = false;
        recording = true;
        try {
            const target = captureTarget(snapshot, fileKey(document.uri.fsPath), line, fingerprint(document.getText()));
            const status = quickPass ? "passed" : (await vscode.window.showQuickPick(outcomeOptions, {
                placeHolder: `Record a result for case ${target.caseId}`,
            }))?.status;
            if (!status || !sameTarget()) {
                return;
            }

            attempted = true;
            await recordFirstResult(
                (args) => invoke(executable, folder.fsPath, args),
                target,
                status,
                sameTarget,
            );
        } catch (error) {
            if (sameRun()) {
                if (error.code === "result_exists") {
                    vscode.window.showWarningMessage("This case already has a saved result. qar kept it.");
                } else if (error.code === "run_closed") {
                    vscode.window.showWarningMessage("This run is closed. qar did not record a result.");
                } else if (error.code === "identity_not_configured") {
                    vscode.window.showWarningMessage("Configure your writer with qar config identity --from-git or set a name and email explicitly.");
                } else {
                    vscode.window.showWarningMessage(error.message);
                }
            }
        } finally {
            if (attempted && sameRun()) {
                await refresh();
            }
            recording = false;
        }
    }

    context.subscriptions.push(
        changed, problems, tree, ...icons.values(),
        { dispose() { disposed = true; request?.abort(); } },
        vscode.commands.registerCommand("qar.pickRun", pickRun),
        vscode.commands.registerCommand("qar.refresh", refresh),
        vscode.commands.registerCommand("qar.clearRun", () => select(undefined)),
        vscode.commands.registerCommand("qar.quickPass", () => recordResult(true)),
        vscode.commands.registerCommand("qar.recordResult", () => recordResult(false)),
        vscode.workspace.onDidChangeWorkspaceFolders(() => {
            if (selected && activeFolder()?.toString() !== selected.folder) {
                void select(undefined);
            }
        }),
        vscode.workspace.onDidChangeConfiguration((event) => {
            if (event.affectsConfiguration("qar.executablePath") && selected) {
                void refresh();
            }
        }),
        vscode.window.onDidChangeVisibleTextEditors((editors) => {
            for (const editor of editors) {
                paint(editor);
                const file = snapshot?.files.get(fileKey(editor.document.uri.fsPath));
                if (editor.document.uri.scheme === "file" && file?.diagnostics.length) {
                    publishFileProblems(file, editor.document);
                }
            }
        }),
        vscode.workspace.onDidChangeTextDocument(({ document }) => {
            const file = snapshot?.files.get(fileKey(document.uri.fsPath));
            if (document.uri.scheme !== "file" || !file) {
                return;
            }
            for (const editor of vscode.window.visibleTextEditors) {
                if (editor.document === document) {
                    paint(editor);
                }
            }
            if (file.diagnostics.length > 0) {
                publishFileProblems(file, document);
            }
        }),
        vscode.workspace.onDidSaveTextDocument((document) => {
            if (!selected || document.uri.scheme !== "file") {
                return;
            }
            const file = fileKey(document.uri.fsPath);
            const managed = !snapshot || file.startsWith(fileKey(snapshot.managedRoot) + path.sep);
            const config = snapshot
                ? file === fileKey(path.join(snapshot.root, "qar.toml"))
                : path.basename(document.fileName) === "qar.toml";
            if (config || (managed && path.extname(document.fileName) === ".md")) {
                void refresh();
            }
        }),
    );

    const saved = context.workspaceState.get("qar.activeRun");
    if (saved && saved.folder === activeFolder()?.toString()) {
        void select(saved);
    }
}

module.exports = { activate };
