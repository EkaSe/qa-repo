const assert = require("node:assert/strict");
const path = require("node:path");
const { fileKey, filesystemPath, fingerprint, workspaceModel, bufferOverlays, detailIds, nextOutstanding, savedCase } = require("../model");

const root = path.resolve("checkout");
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
const model = workspaceModel(index, run);
assert.deepEqual(model.orphaned.map((member) => member.id), ["2"]);
assert.deepEqual(model.unresolved.map((member) => member.id), ["3"]);
assert.equal(model.run.case_count, 3);
const current = model.files.get(fileKey(path.join(root, "cases", moved)));
assert.deepEqual(current.rows.map((row) => row.status), ["passed", "unresolved", "outside", "unresolved"]);
assert.deepEqual(current.rows[0].range, range);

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
console.log("qar VS Code model checks passed");
