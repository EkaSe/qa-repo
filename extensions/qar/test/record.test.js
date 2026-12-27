const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { invoke } = require("../cli");
const { fileKey, fingerprint, workspaceModel } = require("../model");
const { captureTarget, captureExistingTarget, recordFirstResult, editExistingResult } = require("../record");

const binary = process.argv[2] ? path.resolve(process.argv[2]) : path.resolve(
    __dirname, "../../../target/standalone/release", process.platform === "win32" ? "qar.exe" : "qar",
);
const markdown = "- [ ] Sign in <!-- test id=1 -->\n- [ ] Sign out <!-- test id=2 -->\n";
const alwaysCurrent = () => true;
const isWrite = ([command, action]) => command === "result" && action === "record";
const code = (expected) => (error) => error.code === expected;
const junitCases = [];

async function linkedCheck(id, name, check) {
    let result = "<failure/>";
    try {
        const value = await check();
        result = "";
        return value;
    } finally {
        junitCases.push(`  <testcase classname="qar.editor" name="${name}"><properties><property name="qar.case_id" value="${id}"/></properties>${result}</testcase>`);
    }
}

async function testExecution() {
    const temporaryDirectory = await fs.realpath(os.tmpdir());
    const root = await fs.mkdtemp(path.join(temporaryDirectory, "qar-editor-record-"));
    const previousIdentity = process.env.QAR_CONFIG_FILE;
    process.env.QAR_CONFIG_FILE = path.join(root, "identity.toml");
    try {
        const cases = path.join(root, "cases");
        const document = path.join(cases, "auth.md");
        await Promise.all([fs.mkdir(path.join(root, ".git")), fs.mkdir(cases)]);
        await Promise.all([
            fs.writeFile(document, markdown),
            fs.writeFile(process.env.QAR_CONFIG_FILE,
                'version = 1\n[user]\nname = "Editor test"\nemail = "editor@example.invalid"\nkind = "human"\n'),
        ]);

        const call = (args, input) => invoke(binary, root, args, undefined, input);
        const bundled = await invoke("", root, ["catalog", "index"], undefined, undefined, binary);
        assert.equal(bundled.files[0].path, "auth.md");
        const create = () => call(["run", "create"]);
        const getRun = (id) => call(["run", "cases", id]);
        async function target(run, line = 0, capture = captureTarget) {
            const [index, data] = await Promise.all([call(["catalog", "index"]), getRun(run.id)]);
            return capture(workspaceModel(index, data), fileKey(document), line, fingerprint(markdown));
        }

        const run = await create();
        const disk = await call(["catalog", "index"]);
        const overlayInput = (files, managed = disk.managed_directory) => ({
            repository_root: disk.repository_root, managed_directory: managed, files,
        });
        const overlaid = await call(["catalog", "index", "--overlays"], overlayInput({
            "auth.md": "\n- [ ] Unsaved wording <!-- test id=1 -->\n- [ ] Duplicate <!-- test id=1 -->\n",
        }));
        assert.deepEqual(overlaid.files[0].cases.map((item) => item.identity), ["duplicate", "duplicate"]);
        assert.equal(overlaid.files[0].cases[0].range.start.line, 1);
        await assert.rejects(call(["catalog", "index", "--overlays"], overlayInput({ "../external.md": "- [ ] Outside" })),
            code("catalog_load_failed"));
        await assert.rejects(call(["catalog", "index", "--overlays"], overlayInput({}, "old-location")), code("catalog_moved"));
        assert.equal((await call(["catalog", "index"])).files[0].cases[0].range.start.line, 0);
        const editorTarget = await target(run);
        let contenders;
        let editorWrites = 0;
        const editor = recordFirstResult(async (args) => {
            if (!isWrite(args)) {
                return call(args);
            }
            editorWrites += 1;
            contenders = await Promise.allSettled([
                call(args),
                call(["result", "record", run.id, "1", "--status", "failed", "--execution-source", "agent"]),
            ]);
            if (contenders[0].status === "rejected") {
                throw contenders[0].reason;
            }
            return contenders[0].value;
        }, editorTarget, "passed", alwaysCurrent);
        const [editorOutcome] = await Promise.allSettled([editor]);
        assert.equal(editorWrites, 1);
        assert.equal(contenders.filter((result) => result.status === "fulfilled").length, 1);
        assert.equal(contenders.find((result) => result.status === "rejected").reason.code, "result_exists");
        assert.equal(editorOutcome.status, contenders[0].status);
        const winner = contenders.find((result) => result.status === "fulfilled");
        const saved = (await getRun(run.id)).cases[0].result;
        assert.deepEqual(saved, winner.value.result);
        assert.equal(saved.revision, "1");

        const ordinary = await recordFirstResult(call, await target(run, 1), "blocked", alwaysCurrent);
        assert.equal(ordinary.result.status, "blocked");
        assert.equal(ordinary.result.execution_source, "manual");
        assert.equal(ordinary.result.attribution.writer.name, "Editor test");
        const cancellationRun = await create();
        const cancellationTarget = await target(cancellationRun);
        let currentTarget = true;
        const cancelledCall = async (args) => {
            assert.notEqual(args[0], "result", "a cancelled submission must not reach a result write");
            const response = await call(args);
            if (args[0] === "catalog") currentTarget = false;
            return response;
        };
        await assert.rejects(recordFirstResult(cancelledCall, cancellationTarget, "passed", () => currentTarget),
            code("action_cancelled"));
        assert.equal((await getRun(cancellationRun.id)).cases[0].result, null);
        currentTarget = true;
        const existingTarget = await target(run, 1, captureExistingTarget);
        await assert.rejects(editExistingResult(cancelledCall, existingTarget,
            { kind: "comment", comment: "Not saved after the target changed" }, () => currentTarget), code("action_cancelled"));
        assert.deepEqual((await getRun(run.id)).cases[1].result, ordinary.result);
        await call(["result", "reset", run.id, "2", "--expected-revision", ordinary.result.revision]);
        await assert.rejects(() => target(run, 1), code("result_exists"));
        assert.equal((await getRun(run.id)).cases[1].result.status, "not_run");

        const closingRun = await create();
        const closingTarget = await target(closingRun);
        let closeRaceWrites = 0;
        // Close after the editor's preflight but before the backend processes its write.
        await assert.rejects(recordFirstResult(async (args) => {
            if (isWrite(args)) {
                closeRaceWrites += 1;
                await call(["run", "close", closingRun.id]);
            }
            return call(args);
        }, closingTarget, "passed", alwaysCurrent), code("run_closed"));
        assert.equal(closeRaceWrites, 1);
        const closed = await getRun(closingRun.id);
        assert.equal(closed.run.state, "closed");
        assert.equal(closed.cases[0].result, null);
        await assert.rejects(recordFirstResult((args) => {
            assert.ok(!isWrite(args), "editor must not submit a write after observing closure");
            return call(args);
        }, closingTarget, "passed", alwaysCurrent), code("run_closed"));

        const open = await create();
        const openTarget = await target(open);
        const duplicate = path.join(cases, "unopened.md");
        await fs.writeFile(duplicate, "- [ ] Duplicate <!-- test id=1 -->\n");
        await assert.rejects(recordFirstResult((args) => {
            assert.ok(!isWrite(args), "editor must validate unopened files before writing");
            return call(args);
        }, openTarget, "passed", alwaysCurrent), code("invalid_case"));
        await fs.unlink(duplicate);

        let uncertainWrites = 0;
        await assert.rejects(recordFirstResult(async (args) => {
            const result = await call(args);
            if (isWrite(args)) {
                uncertainWrites += 1;
                throw new Error("Response lost after commit");
            }
            return result;
        }, openTarget, "passed", alwaysCurrent), code("save_unconfirmed"));
        assert.equal(uncertainWrites, 1);
        assert.equal((await getRun(open.id)).cases[0].result.revision, "1");

        const editing = await create();
        const caseOneDetails = path.join(root, "agent-details.json");
        const caseTwoDetails = path.join(root, "opaque-details.json");
        await fs.writeFile(caseOneDetails, '{"comment":"Agent note","evidence":{"log":"run.log","offset":9007199254740993}}');
        await fs.writeFile(caseTwoDetails, '["opaque",9007199254740995]');
        const humanIdentity = process.env.QAR_CONFIG_FILE;
        const agentIdentity = path.join(root, "agent.toml");
        await fs.writeFile(agentIdentity,
            'version = 1\n[user]\nname = "Agent test"\nemail = "agent@example.invalid"\nkind = "agent"\n');
        process.env.QAR_CONFIG_FILE = agentIdentity;
        await call(["result", "record", editing.id, "1", "--status", "failed", "--execution-source", "agent", "--details-file", caseOneDetails]);
        await call(["result", "record", editing.id, "2", "--status", "failed", "--execution-source", "agent", "--details-file", caseTwoDetails]);
        process.env.QAR_CONFIG_FILE = humanIdentity;

        const view = await call(["run", "view", editing.id], ["1", "1"]);
        assert.equal(view.run.completed, 2);
        assert.equal(view.cases.length, 2);
        assert.equal(view.cases[0].result.details.evidence.log, "run.log");
        assert.deepEqual(view.cases[1].result, {status:"failed", revision:"1", execution_source:"agent"});
        const compact = await call(["run", "view", editing.id], []);
        assert.deepEqual(compact.cases[0].result, {status:"failed", revision:"1", execution_source:"agent"});

        const captureEdit = (line = 0) => target(editing, line, captureExistingTarget);
        const comment = await linkedCheck("86", "comment_preserves_execution_source", async () => {
            const prior = (await getRun(editing.id)).cases[0].result;
            const saved = await editExistingResult(call, await captureEdit(), { kind: "comment", comment: "Editor note" }, alwaysCurrent);
            assert.equal(saved.result.status, prior.status);
            assert.equal(saved.result.execution_source, prior.execution_source);
            assert.equal(saved.result.attribution.writer.name, "Editor test");
            assert.equal(saved.result.revision, "2");
            assert.deepEqual(saved.result.details, { ...prior.details, comment: "Editor note" });
            return saved;
        });

        const outcome = await editExistingResult(call, await captureEdit(), { kind: "outcome", status: "passed" }, alwaysCurrent);
        assert.equal(outcome.result.execution_source, "manual");
        assert.equal(outcome.result.status, "passed");
        assert.deepEqual(outcome.result.details, comment.result.details);
        const reset = await editExistingResult(call, await captureEdit(), { kind: "outcome", status: "not_run" }, alwaysCurrent);
        assert.equal(reset.result.execution_source, null);
        assert.equal(reset.result.status, "not_run");
        assert.deepEqual(reset.result.details, comment.result.details);
        const cleared = await editExistingResult(call, await captureEdit(), { kind: "comment", comment: null }, alwaysCurrent);
        assert.equal(cleared.result.status, "not_run");
        assert.equal(cleared.result.details.comment, undefined);
        assert.equal(cleared.result.details.evidence.log, "run.log");

        await assert.rejects(editExistingResult(call, await captureEdit(1),
            { kind: "comment", comment: "Do not replace opaque details" }, alwaysCurrent), code("opaque_details"));
        const opaque = await editExistingResult(call, await captureEdit(1),
            { kind: "outcome", status: "skipped" }, alwaysCurrent);
        assert.equal(opaque.result.details[0], "opaque");

        const staleEdit = await captureEdit();
        let attemptedEdit = 0;
        await assert.rejects(editExistingResult(async (args) => {
            if (args[0] === "result") {
                attemptedEdit += 1;
                await call(["result", "comment", editing.id, "1", "--expected-revision", staleEdit.result.revision, "--comment", "CLI wins"]);
            }
            return call(args);
        }, staleEdit, { kind: "outcome", status: "failed" }, alwaysCurrent), code("revision_conflict"));
        assert.equal(attemptedEdit, 1);
        const afterRace = (await getRun(editing.id)).cases[0].result;
        assert.equal(afterRace.details.comment, "CLI wins");
        assert.equal(afterRace.status, "not_run");
        await assert.rejects(editExistingResult((args) => {
            assert.notEqual(args[0], "result", "an observed stale draft must not submit a write");
            return call(args);
        }, staleEdit, { kind: "comment", comment: "Stale draft" }, alwaysCurrent), code("revision_conflict"));

        const draftAtClose = await captureEdit();
        await assert.rejects(editExistingResult(async (args) => {
            if (args[0] === "result") {
                await call(["run", "close", editing.id]);
            }
            return call(args);
        }, draftAtClose, { kind: "comment", comment: "Closed before save" }, alwaysCurrent), code("run_closed"));
        assert.deepEqual((await getRun(editing.id)).cases[0].result, afterRace);
        const archive = path.join(root, "closed.json");
        await call(["run", "export", editing.id, "--out", archive]);
        const exported = await fs.readFile(archive, "utf8");
        assert.match(exported, /"offset": 9007199254740993/);
        assert.match(exported, /"opaque",\s+9007199254740995/);
        assert.equal(await fs.readFile(document, "utf8"), markdown);

        execFileSync("git", ["init", "--quiet", "--template="], { cwd: root });
        await fs.writeFile(path.join(root, "qar.toml"), 'version = 1\nmanaged_directory = "cases"\n');
        const draftFile = path.join(cases, "draft.md");
        await fs.writeFile(draftFile, "- [ ] Allocate this case\n");
        const fixed = await call(["fix"]);
        assert.equal(fixed.assigned, 1);
        assert.match(await fs.readFile(draftFile, "utf8"), /<!-- test id=3 -->/);
        assert.equal(await fs.readFile(document, "utf8"), markdown);
    } finally {
        if (previousIdentity === undefined) {
            delete process.env.QAR_CONFIG_FILE;
        } else {
            process.env.QAR_CONFIG_FILE = previousIdentity;
        }
        const resolved = await fs.realpath(root);
        assert.equal(resolved, root);
        assert.equal(path.dirname(resolved), temporaryDirectory);
        await fs.rm(resolved, { recursive: true, force: true });
    }
}

testExecution().finally(async () => {
    const report = process.env.QAR_EXTENSION_JUNIT;
    if (report) {
        await fs.writeFile(report, ['<?xml version="1.0" encoding="UTF-8"?>',
            '<testsuite name="qar editor integration">', ...junitCases, '</testsuite>', ''].join("\n"), { flag: "wx" });
    }
}).then(() => console.log("qar editor recording integration checks passed")).catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
