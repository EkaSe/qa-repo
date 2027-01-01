const { labels } = require("./model");

function createTestingPrototype(vscode, record, isCurrent, onStatusPublished) {
    const controller = vscode.tests.createTestController("qar.manual", "qar Manual Runs");
    const runnable = new vscode.TestTag("manual");
    let rows = new Map();
    let projected = new Map();
    let recording = false;
    let activeCancellation;
    let disposed = false;

    function sync(states, restoreFolder) {
        const nextRows = new Map();
        function reconcile(collection, specs) {
            const ids = new Set(specs.map((spec) => spec.id));
            const removed = [];
            collection.forEach((item) => { if (!ids.has(item.id)) removed.push(item.id); });
            removed.forEach((id) => collection.delete(id));
            for (const spec of specs) {
                let item = collection.get(spec.id);
                if (!item) {
                    item = controller.createTestItem(spec.id, spec.label, spec.uri);
                    collection.add(item);
                }
                item.label = spec.label;
                item.description = spec.description;
                const pendingRange = spec.row?.location && !spec.range && item.range;
                if (!pendingRange) {
                    if (!spec.range || !item.range?.isEqual?.(spec.range)) item.range = spec.range;
                    if (spec.runnable && !item.tags?.length) item.tags = [runnable];
                    if (!spec.runnable && item.tags?.length) item.tags = [];
                }
                if (spec.row) nextRows.set(item, spec.row);
                reconcile(item.children, spec.children ?? []);
            }
        }

        const roots = [];
        for (const [folder, state] of states) {
            const snapshot = state.snapshot;
            if (!snapshot) continue;
            const runId = snapshot.run.id;
            const open = snapshot.run.state === "open";
            const groups = new Map();
            const currentFiles = new Map();
            function group(id, label, uri) {
                if (!groups.has(id)) groups.set(id, { id, label, uri, children: [] });
                return groups.get(id);
            }
            function add(parent, member, location) {
                const status = member.result?.status ?? "not_run";
                const located = location && currentFiles.get(location.path);
                const range = located ? location.range : undefined;
                const canRecord = open && snapshot.absenceReliable !== false && !!located;
                parent.runnable ||= canRecord;
                parent.children.push({
                    id: `case:${member.id}`,
                    label: member.label || `Case ${member.id}`,
                    description: [`#${member.id}`, labels[status], !location && member.original_path]
                        .filter(Boolean).join(" · "),
                    uri: location ? vscode.Uri.file(location.absolute) : undefined,
                    range: range && new vscode.Range(range.start.line, range.start.character, range.end.line, range.end.character),
                    runnable: canRecord,
                    row: { folder, runId, status, id: member.id, location, canRecord },
                });
            }
            for (const location of snapshot.locations) {
                if (!currentFiles.has(location.path)) {
                    currentFiles.set(location.path, isCurrent(state, location));
                }
                add(group(`file:${location.path}`, location.path, vscode.Uri.file(location.absolute)),
                    snapshot.members.get(location.id), location);
            }
            for (const [key, title] of [["orphaned", "Orphaned"], ["unresolved", "Unresolved"]]) {
                for (const member of snapshot[key]) add(group(key, title), member);
            }
            const children = [...groups.values()];
            roots.push({
                id: `${folder}:${runId}`,
                label: `${state.folder.name} · ${snapshot.run.name || runId.slice(0, 8)}`,
                description: open ? "Open" : "Closed",
                runnable: children.some((child) => child.runnable),
                children,
            });
        }
        reconcile(controller.items, roots);
        rows = nextRows;
        if (restoreFolder !== undefined) {
            for (const [item, row] of rows) {
                if (row.folder === restoreFolder) projected.delete(item);
            }
        }
        if (!recording) project();
    }

    function publish(run, item, status, previous) {
        switch (status) {
            case "passed": run.passed(item); break;
            case "failed": run.failed(item, new vscode.TestMessage("Failed in qar.")); break;
            case "skipped": run.skipped(item); break;
            case "blocked": run.errored(item, new vscode.TestMessage("Blocked in qar.")); break;
            case "not_run":
                if (previous && previous !== "not_run") controller.invalidateTestResults(item);
                break;
        }
    }

    function project() {
        const updates = [...rows].filter(([item, row]) =>
            row.status !== (projected.get(item) ?? "not_run"));
        const outcomes = updates.filter(([item, row]) => {
            if (row.status !== "not_run") return true;
            controller.invalidateTestResults(item);
            return false;
        });
        if (outcomes.length) {
            const request = new vscode.TestRunRequest(outcomes.map(([item]) => item));
            const run = controller.createTestRun(request, "qar status sync", false);
            for (const [item, row] of outcomes) publish(run, item, row.status);
            run.end();
        }
        projected = new Map([...rows].map(([item, row]) => [item, row.status]));
        if (outcomes.length) onStatusPublished?.(outcomes);
    }

    controller.createRunProfile("Record qar result", vscode.TestRunProfileKind.Run, async (request, token) => {
        const run = controller.createTestRun(request, "qar manual action", false);
        const ownsRecording = !recording;
        if (ownsRecording) recording = true;
        const cancellation = new vscode.CancellationTokenSource();
        const subscriptions = [token, run.token].map((source) =>
            source.onCancellationRequested(() => cancellation.cancel()));
        if (ownsRecording) activeCancellation = cancellation;
        try {
            if (!ownsRecording || token.isCancellationRequested) return;
            const excluded = new Set(request.exclude);
            const choices = [];
            const visited = new Set();
            function visit(item) {
                if (excluded.has(item) || visited.has(item)) return;
                visited.add(item);
                const row = rows.get(item);
                if (row?.canRecord) {
                    choices.push({ item, label: item.label, description: `${item.description} · ${row.location.path}` });
                }
                item.children.forEach(visit);
            }
            if (request.include) request.include.forEach(visit);
            else controller.items.forEach(visit);
            const selected = choices.length === 1 ? choices[0] : choices.length > 1
                ? await vscode.window.showQuickPick(choices, { title: "Choose one qar case to record" }, cancellation.token)
                : undefined;
            if (!selected || cancellation.token.isCancellationRequested) return;
            const current = rows.get(selected.item);
            if (!current?.canRecord) return;
            await record(current, cancellation.token);
            const latest = rows.get(selected.item);
            if (latest && !disposed) {
                publish(run, selected.item, latest.status, projected.get(selected.item));
                projected.set(selected.item, latest.status);
            }
        } finally {
            subscriptions.forEach((subscription) => subscription.dispose());
            cancellation.dispose();
            run.end();
            if (ownsRecording) {
                activeCancellation = undefined;
                recording = false;
                if (!disposed) project();
            }
        }
    }, true, runnable);

    return {
        sync,
        dispose() {
            disposed = true;
            activeCancellation?.cancel();
            controller.dispose();
        },
    };
}

module.exports = { createTestingPrototype };
