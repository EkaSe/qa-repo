const assert = require("node:assert/strict");
const { createTestingPrototype } = require("../testing");

function collection() {
    const items = new Map();
    return {
        add: (item) => items.set(item.id, item),
        get: (id) => items.get(id),
        delete: (id) => items.delete(id),
        forEach: (visit) => items.forEach((item) => visit(item)),
    };
}

async function checkPrototype() {
    const token = { isCancellationRequested: false, onCancellationRequested: () => ({ dispose() {} }) };
    const runs = [];
    const invalidated = [];
    let handle;
    let choose;
    const controller = {
        items: collection(),
        createRunProfile: (_label, _kind, handler) => { handle = handler; },
        createTestItem: (id, label, uri) => ({ id, label, uri, children: collection() }),
        createTestRun: (_request, label, persist) => {
            assert.equal(persist, false);
            const entry = { label, statuses: [], ended: false };
            const { statuses } = entry;
            runs.push(entry);
            return {
                token, end() { entry.ended = true; },
                passed: (item) => statuses.push([item.id, "passed"]),
                failed: (item) => statuses.push([item.id, "failed"]),
                skipped: (item) => statuses.push([item.id, "skipped"]),
                errored: (item) => statuses.push([item.id, "errored"]),
            };
        },
        invalidateTestResults: (item) => invalidated.push(item),
    };
    const vscode = {
        tests: { createTestController: () => controller },
        Uri: { file: (file) => file },
        Range: class { constructor(line) { this.line = line; } },
        TestTag: class {},
        TestMessage: class {},
        TestRunRequest: class { constructor(include) { this.include = include; } },
        TestRunProfileKind: { Run: 1 },
        CancellationTokenSource: class { get token() { return token; } dispose() {} },
        window: { showQuickPick: async (choices) => choose(choices) },
    };
    const member = (id, status) => ({ id, label: `Case ${id}`, result: status && { status } });
    const location = (member, path, line) => ({
        id: member.id, path, absolute: path, range: { start: { line }, end: { line } },
    });
    const first = member("1");
    const second = member("2", "blocked");
    const orphan = member("3", "skipped");
    const snapshot = {
        run: { id: "run", state: "open" },
        members: new Map([first, second, orphan].map((row) => [row.id, row])),
        locations: [location(first, "one.md", 2), location(second, "one.md", 6)],
        orphaned: [orphan],
        unresolved: [],
    };
    const states = new Map([["folder", { folder: { name: "fixture" }, snapshot }]]);
    const writes = [];
    const publications = [];
    let rangesCurrent = true;
    const prototype = createTestingPrototype(vscode, async (row) => writes.push(row.id), () => rangesCurrent, (entries) => {
        assert.equal(runs.at(-1).ended, true, "the benchmark observes a completed native publication");
        publications.push(entries.map(([item, row]) => [item.id, row.status]));
    });
    prototype.sync(states);
    const root = controller.items.get("folder:run");
    const file = root.children.get("file:one.md");
    const firstItem = file.children.get("case:1");
    const secondItem = file.children.get("case:2");
    assert.equal(firstItem.range.line, 2);
    assert.equal(root.children.get("orphaned").children.get("case:3").uri, undefined);
    assert.deepEqual(runs[0].statuses, [["case:2", "errored"], ["case:3", "skipped"]]);
    assert.deepEqual(publications[0], [["case:2", "blocked"], ["case:3", "skipped"]]);

    second.result = { status: "blocked", details: { comment: "An external comment edit" } };
    prototype.sync(states);
    assert.equal(runs.length, 1, "comment-only edits do not create native history");
    assert.equal(publications.length, 1, "unchanged projected status does not satisfy a benchmark sample");
    second.result = { status: "passed" };
    prototype.sync(states);
    assert.deepEqual(runs[1].statuses, [["case:2", "passed"]]);
    second.result = { status: "not_run" };
    prototype.sync(states);
    assert.deepEqual(invalidated, [secondItem]);
    assert.equal(runs.length, 2, "an external reset invalidates the old badge without publishing another run");

    const other = member("4", "failed");
    states.set("other", { folder: { name: "other" }, snapshot: {
        ...snapshot, members: new Map([[other.id, other]]),
        locations: [location(other, "other.md", 0)], orphaned: [],
    } });
    prototype.sync(states);
    assert.deepEqual(runs.at(-1).statuses, [["case:4", "failed"]]);
    prototype.sync(states, "folder");
    assert.deepEqual(runs.at(-1).statuses, [["case:3", "skipped"]],
        "explicit refresh republishes only saved outcomes in the selected folder");
    assert.deepEqual(invalidated, [secondItem], "the refresh leaves Not Run cases alone");
    const restoredCount = runs.length;
    prototype.sync(states);
    assert.equal(runs.length, restoredCount, "ordinary refresh keeps the restored projection");
    states.delete("other");
    prototype.sync(states);

    await handle({ include: [file], exclude: [secondItem] }, token);
    assert.deepEqual(writes, ["1"]);
    choose = (choices) => choices.find(({ item }) => item.id === "case:2");
    await handle({}, token);
    assert.deepEqual(writes, ["1", "2"], "Run All records only the chosen case");
    choose = () => undefined;
    await handle({}, token);
    await handle({ include: [firstItem] }, { ...token, isCancellationRequested: true });

    rangesCurrent = false;
    prototype.sync(states);
    assert.ok(firstItem.range, "keep the native indicator while a new buffer index is pending");
    await handle({ include: [firstItem] }, token);
    rangesCurrent = true;
    snapshot.locations[0] = location(first, "moved.md", 7);
    prototype.sync(states);
    const moved = root.children.get("file:moved.md").children.get("case:1");
    assert.equal(moved.id, firstItem.id);
    assert.equal(moved.range.line, 7);
    await handle({ include: [firstItem] }, token);
    snapshot.run.state = "closed";
    prototype.sync(states);
    await handle({ include: [moved] }, token);
    assert.deepEqual(writes, ["1", "2"], "cancelled, stale, moved and closed requests are ignored");
}

checkPrototype().catch((error) => { console.error(error); process.exitCode = 1; });
