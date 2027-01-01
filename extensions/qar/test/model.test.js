const assert = require("node:assert/strict");
const path = require("node:path");
const { fileKey, filesystemPath, fingerprint, workspaceModel, bufferOverlays, detailIds, nextOutstanding, savedCase,
    resultFields, recentCaseHistory, recentHistoryLimit, exportFilename, filterCases, rebaseRange, closeAdvice, isCatalogDocument } = require("../model");

const root = path.resolve("checkout");
const exportId = "1b23275d-bd1f-4746-adab-db0f17e6de5e";
assert.equal(exportFilename({ id: exportId, name: "Smoke check" }), "qar-run-Smoke check.json");
assert.equal(exportFilename({ id: exportId, name: ' ../..\\Smoke: <QA>|*?"\u0000. ' }), "qar-run-Smoke QA.json");
assert.equal(exportFilename({ id: exportId, name: "CON" }), "qar-run-CON.json");
assert.equal(exportFilename({ id: exportId, name: "Cafe\u0301" }), "qar-run-Café.json");
for (const name of [undefined, null, "", "  ", "../.\\:*?"]) {
    assert.equal(exportFilename({ id: exportId, name }), `qar-run-${exportId}.json`);
}
const longExportFilename = exportFilename({ id: exportId, name: "🧪".repeat(80) });
assert.equal(longExportFilename, `qar-run-${"🧪".repeat(60)}.json`);
assert.ok(Buffer.byteLength(longExportFilename) <= 255);

const original = "auth.md";
const moved = "moved.md";
const run = {
    run: { id: "run", case_count: 3, completed: 1 },
    cases: [
        { id: "1", label: "Sign in", original_path: original, result: { status: "passed" } },
        { id: "2", label: "Deleted", original_path: original, result: null },
        { id: "3", label: "Duplicate", original_path: original, result: { status: "failed" } },
    ],
};
const range = { start: { line: 12, character: 2 }, end: { line: 12, character: 5 } };
const files = [
    {
        path: moved,
        cases: [
            { id: "1", identity: "assigned", range },
            { id: "3", identity: "duplicate", range },
            { id: "99", identity: "assigned", range },
            { id: null, identity: "missing", range },
        ],
    },
    { path: "unopened.md", cases: [{ id: "3", identity: "duplicate", range }] },
];
const index = { repository_root: root, managed_directory: "cases", files, absence_reliable: true };
assert.equal(isCatalogDocument(index, path.join(root, "cases", "auth.md")), true);
assert.equal(isCatalogDocument(index, path.join(root, "qar.toml")), true);
assert.equal(isCatalogDocument(index, path.join(root, "notes.md")), false);
assert.equal(isCatalogDocument(index, path.join(root, "other", "qar.toml")), false);
assert.equal(isCatalogDocument(index, path.resolve("another-checkout", "cases", "auth.md")), false);
assert.equal(isCatalogDocument(index, path.join(root, "cases", "data.json")), false);
const model = workspaceModel(index, run);
assert.deepEqual(model.orphaned.map((member) => member.id), ["2"]);
assert.deepEqual(model.unresolved.map((member) => member.id), ["3"]);
assert.equal(model.run.case_count, 3);
const current = model.files.get(fileKey(path.join(root, "cases", moved)));
assert.deepEqual(current.rows.map((row) => row.status), ["passed", "unresolved", "outside", "unresolved"]);
assert.deepEqual(current.rows[0].range, range);

const excludedModel = workspaceModel(index, {
    ...run, cases: run.cases.map((member) => ({ ...member, included: member.id !== "1" })),
});
assert.equal(excludedModel.members.has("1"), false);
assert.equal(excludedModel.excluded.get("1").result.status, "passed");
assert.equal(excludedModel.files.get(fileKey(path.join(root, "cases", moved))).rows[0].status, "outside");
assert.equal(excludedModel.locations.some((row) => row.id === "1"), false);
assert.deepEqual(excludedModel.orphaned.map((member) => member.id), ["2"]);
assert.deepEqual(filterCases(excludedModel, "outside").map((row) => row.id), ["1", "99", null]);
assert.deepEqual(filterCases(model, "manual"), []);
const sourceModel = workspaceModel(index, { ...run, cases: run.cases.map((member) => ({
    ...member, result: { status: "passed", execution_source: member.id === "1" ? "automation" : "manual" },
})) });
assert.deepEqual(filterCases(sourceModel, "automation").map((row) => row.id), ["1"]);
assert.deepEqual(filterCases(sourceModel, "manual").map((row) => row.id), ["2", "3"]);
assert.equal(filterCases(sourceModel, "all").length, 5);

assert.deepEqual(rebaseRange(range, [{ range: { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } },
    text: "🧪\n" }]), { start: { line: 13, character: 2 }, end: { line: 13, character: 5 } });
assert.deepEqual(rebaseRange(range, [{ range: { start: { line: 12, character: 8 }, end: { line: 12, character: 8 } },
    text: "more instructions" }]), range);
assert.equal(rebaseRange(range, [{ range: { start: { line: 12, character: 0 }, end: { line: 13, character: 0 } },
    text: "" }]), undefined);

assert.deepEqual(closeAdvice({ run: { commit_id: "a" }, head: "a", dirty: false }), { warnings: [], canBind: false });
assert.equal(closeAdvice({ run: { commit_id: null }, head: "a", dirty: false }).canBind, true);
assert.equal(closeAdvice({ run: { commit_id: "a" }, head: "b", dirty: false }).canBind, true);
assert.equal(closeAdvice({ run: { commit_id: "a" }, head: "b", dirty: true }).canBind, false);
assert.equal(closeAdvice({ run: { commit_id: "a" }, head: "b", dirty: false }, 1).canBind, false);
assert.ok(closeAdvice({ run: {}, head: null, dirty: null, git_error: "Git missing" }).warnings.length >= 2);

const incomplete = workspaceModel({ ...index, absence_reliable: false }, run);
assert.deepEqual(incomplete.orphaned, []);
assert.deepEqual(incomplete.unresolved.map((member) => member.id), ["2", "3"]);
assert.equal(workspaceModel(index, { ...run, cases: [{ ...run.cases[0], result: null }] })
    .files.get(fileKey(path.join(root, "cases", moved))).rows[0].status, "not_run");

assert.equal(fingerprint("A\r\n🧪\rB"), fingerprint("A\n🧪\nB"));
assert.notEqual(fingerprint("A\n🧪\nB"), fingerprint("B\n🧪\nA"));
assert.equal(filesystemPath("\\\\?\\C:\\repo"), "C:\\repo");
assert.equal(filesystemPath("\\\\?\\UNC\\server\\repo"), "\\\\server\\repo");
const managed = path.join(root, "cases");
const visible = path.join(managed, moved);
assert.deepEqual(bufferOverlays(index, new Map([
    [fileKey(visible), {getText: () => "dirty buffer"}],
    [fileKey(path.join(root, "notes.md")), {getText: () => "outside"}],
])), { [moved]: "dirty buffer" });
assert.deepEqual(detailIds(index, managed, new Set([fileKey(visible)])), ["1", "99"]);
assert.equal(savedCase(index, managed, fileKey(visible), "1"), true);
assert.equal(savedCase(index, managed, fileKey(visible), "3"), false);
assert.equal(savedCase(index, managed, fileKey(path.join(managed, "unopened.md")), "1"), false);

const locations = [
    { id: "1", absolute: visible, status: "not_run", range },
    { id: "2", absolute: visible, status: "passed", range: {start:{line: 13}} },
    { id: "3", absolute: visible, status: "not_run", range: {start:{line: 14}} },
];
assert.equal(nextOutstanding(locations, fileKey(visible), 12, 1).id, "3");
assert.equal(nextOutstanding(locations, fileKey(visible), 14, 1).id, "1");
assert.equal(nextOutstanding(locations, fileKey(visible), 14, -1).id, "1");

assert.deepEqual(resultFields(null), [["Status", "Not run"]]);
assert.deepEqual(resultFields({
    status: "failed", execution_source: "agent",
    attribution: { writer: { name: "Writer" }, updated_at: "2026-01-02T03:04:05Z" },
    details: { comment: "First line\nSecond line" },
}), [
    ["Status", "Failed"], ["Execution source", "agent"], ["Last writer", "Writer"],
    ["Updated", "2026-01-02T03:04:05Z"], ["Comment", "First line\nSecond line"],
]);

async function checkHistory() {
    const calls = [];
    const runs = [{ id: "current" }, ...Array.from({ length: recentHistoryLimit + 2 }, (_, index) =>
        ({ id: `run-${index}` }))];
    const comment = { id: "1", result: { status: "failed", details: { comment: "Saved in an older run" } } };
    const history = await recentCaseHistory(async (args) => {
        calls.push(args);
        if (args[1] === "list") return { runs };
        if (args[2] === "run-0") return { cases: [comment] };
        if (args[2] === "run-3") return { cases: [{ id: "1", result: null }] };
        return { cases: [] };
    }, "1", "current");
    assert.deepEqual(calls[0], ["run", "list", "--state", "closed"]);
    assert.deepEqual(calls.slice(1), runs.slice(1, recentHistoryLimit + 1).map(({ id }) =>
        ["run", "cases", id, "--id", "1"]));
    assert.deepEqual(history.map(({ run }) => run.id), ["run-0", "run-3"]);
    assert.equal(history[0].member.result.details.comment, "Saved in an older run");
    assert.equal(history[1].member.result, null);
}

checkHistory().then(() => console.log("qar VS Code model checks passed")).catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
