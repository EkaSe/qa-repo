const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { invoke } = require("../cli");
const { fileKey, fingerprint, workspaceModel } = require("../model");
const { captureTarget, recordFirstResult } = require("../record");

const binary = process.argv[2] ? path.resolve(process.argv[2]) : path.resolve(
    __dirname, "../../../target/standalone/release", process.platform === "win32" ? "qar.exe" : "qar",
);
const markdown = "- [ ] Sign in <!-- test id=1 -->\n- [ ] Sign out <!-- test id=2 -->\n";
const alwaysCurrent = () => true;
const isWrite = ([command, action]) => command === "result" && action === "record";
const code = (expected) => (error) => error.code === expected;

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

        const call = (args) => invoke(binary, root, args);
        const create = () => call(["run", "create"]);
        const getRun = (id) => call(["run", "cases", id]);
        async function target(run, line = 0) {
            const [index, data] = await Promise.all([call(["catalog", "index"]), getRun(run.id)]);
            return captureTarget(workspaceModel(index, data), fileKey(document), line, fingerprint(markdown));
        }

        const run = await create();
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

testExecution().then(() => console.log("qar editor recording integration checks passed")).catch((error) => {
    console.error(error);
    process.exitCode = 1;
});
