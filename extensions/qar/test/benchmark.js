const assert = require("node:assert/strict");
const { writeFile } = require("node:fs/promises");
const { performance } = require("node:perf_hooks");
const vscode = require("vscode");
const { invoke } = require("../cli");

async function timePublication(event, editor, runId, status, action) {
    let subscription;
    let timeout;
    const observed = new Promise((resolve, reject) => {
        subscription = event((entries) => {
            const match = entries.some(([item, row]) =>
                row.runId === runId && row.id === "1" && row.status === status &&
                item.id === "case:1" && item.uri?.toString() === editor.document.uri.toString() &&
                item.range?.start.line === 2);
            if (match) resolve(performance.now());
        });
        timeout = setTimeout(() => reject(new Error(`Timed out waiting for case 1 to publish ${status}.`)), 25_000);
    });
    const start = performance.now();
    try {
        const [published, acknowledged] = await Promise.all([
            observed,
            action().then(() => performance.now()),
        ]);
        return { totalMs: published - start, actionMs: acknowledged - start, afterActionMs: published - acknowledged };
    } finally {
        subscription.dispose();
        clearTimeout(timeout);
    }
}

async function run() {
    const root = vscode.workspace.workspaceFolders[0].uri;
    const runId = process.env.QAR_BENCHMARK_RUN;
    const binary = vscode.workspace.getConfiguration("qar").get("executablePath");
    const extension = vscode.extensions.getExtension("EkaSe.qar");
    assert.ok(extension);
    assert.equal(extension.isActive, false, "start with a fresh profile and no opened QAR view");
    const start = performance.now();
    const benchmark = await extension.activate();
    const activationMs = performance.now() - start;
    const document = await vscode.workspace.openTextDocument(vscode.Uri.joinPath(root, "cases", "checklist-000.md"));
    const editor = await vscode.window.showTextDocument(document);

    const first = await timePublication(benchmark.onStatusPublished, editor, runId, "passed",
        () => benchmark.selectRun(runId));
    const write = await timePublication(benchmark.onStatusPublished, editor, runId, "failed", async () => {
        const response = await invoke(binary, root.fsPath, [
            "result", "set-status", runId, "1", "--expected-revision", "1",
            "--status", "failed", "--execution-source", "automation",
        ]);
        assert.equal(response.result.status, "failed");
        assert.equal(response.result.revision, "2");
    });
    await writeFile(process.env.QAR_BENCHMARK_RESULT, JSON.stringify({
        vsCode: vscode.version, activationMs,
        firstStatusMs: first.totalMs,
        refreshAfterWriteMs: write.afterActionMs,
        cliWriteMs: write.actionMs,
        writeToStatusMs: write.totalMs,
    }));
}

module.exports = { run };
