const { execFile } = require("node:child_process");
const { createHash } = require("node:crypto");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { promisify } = require("node:util");
const { pathToFileURL } = require("node:url");

const execute = promisify(execFile);
const repository = path.resolve(__dirname, "..");
const extensionPath = path.join(repository, "extensions", "qar");
const sizes = [100, 1_000, 10_000];
const casesPerFile = 100;

async function seed(root, binary, env, count) {
    const managed = path.join(root, "cases");
    await fs.mkdir(managed, { recursive: true });
    await execute("git", ["init", "--quiet", "--template=", root], { env, windowsHide: true });
    for (let offset = 0; offset < count; offset += casesPerFile) {
        const file = String(offset / casesPerFile).padStart(3, "0");
        const lines = ["# Benchmark checklist", ""];
        for (let index = offset + 1; index <= Math.min(count, offset + casesPerFile); index++) {
            lines.push(`- [ ] Verify the saved flow for example ${index} <!-- test id=${index} -->`,
                "  - [ ] Check the resulting state",
                "");
        }
        await fs.writeFile(path.join(managed, `checklist-${file}.md`), lines.join("\n"));
    }

    async function cli(...args) {
        const { stdout } = await execute(binary, [...args, "--format", "json"], {
            cwd: root, env, windowsHide: true,
        });
        return JSON.parse(stdout);
    }
    await cli("config", "identity", "--name", "QAR Benchmark", "--email", "benchmark@example.invalid", "--kind", "automation");
    const { result: run } = await cli("run", "create", "--name", `Benchmark ${count}`);
    if (run.case_count !== count) throw new Error(`Fixture has ${run.case_count} members, expected ${count}.`);
    for (const [index, status] of ["passed", "failed", "skipped", "blocked"].entries()) {
        await cli("result", "record", run.id, String(index + 1), "--status", status, "--execution-source", "automation");
    }
    return run.id;
}

async function sample(output, code, binary, count) {
    const scratch = await fs.mkdtemp(path.join(output, "sample-"));
    const root = path.join(scratch, "checkout");
    const profile = path.join(scratch, "profile");
    const result = path.join(scratch, "result.json");
    const env = {
        ...process.env,
        QAR_CONFIG_FILE: path.join(scratch, "identity.toml"),
        QAR_BENCHMARK_RESULT: result,
    };
    delete env.ELECTRON_RUN_AS_NODE;
    delete env.VSCODE_DEV;
    for (const name of Object.keys(env)) {
        if (name.toUpperCase().startsWith("GIT_")) delete env[name];
    }
    try {
        env.QAR_BENCHMARK_RUN = await seed(root, binary, env, count);
        const user = path.join(profile, "User");
        await fs.mkdir(user, { recursive: true });
        await fs.writeFile(path.join(user, "settings.json"), JSON.stringify({
            "qar.executablePath": binary,
            "security.workspace.trust.enabled": false,
            "testing.automaticallyOpenTestResults": "neverOpen",
            "testing.saveBeforeTest": false,
            "workbench.startupEditor": "none",
            "workbench.enableExperiments": false,
            "chat.disableAIFeatures": true,
            "telemetry.telemetryLevel": "off",
            "update.mode": "none",
        }));
        await execute(code, [
            "--user-data-dir", profile,
            "--extensions-dir", path.join(scratch, "extensions"),
            "--disable-extensions", "--disable-gpu", "--skip-welcome", "--skip-release-notes",
            `--extensionDevelopmentPath=${extensionPath}`,
            `--extensionTestsPath=${path.join(extensionPath, "test", "benchmark.js")}`,
            `--folder-uri=${pathToFileURL(root).href}`,
        ], { env, windowsHide: true, timeout: 75_000, maxBuffer: 8 * 1024 * 1024 });
        return JSON.parse(await fs.readFile(result, "utf8"));
    } finally {
        const resolved = await fs.realpath(scratch);
        if (path.dirname(resolved) !== output || !path.basename(resolved).startsWith("sample-")) {
            throw new Error("Unexpected temporary benchmark directory.");
        }
        await fs.rm(resolved, { recursive: true, force: true, maxRetries: 8, retryDelay: 200 });
    }
}

function median(values) {
    const sorted = [...values].sort((a, b) => a - b);
    return (sorted[Math.floor((sorted.length - 1) / 2)] + sorted[Math.ceil((sorted.length - 1) / 2)]) / 2;
}

async function main() {
    const [codePath, binaryPath, repetitions = "5"] = process.argv.slice(2);
    const samples = Number(repetitions);
    if (!codePath || !binaryPath || !Number.isSafeInteger(samples) || samples < 1) {
        throw new Error("Usage: node scripts/benchmark-vscode.js PATH_TO_CODE_EXECUTABLE PATH_TO_QAR [SAMPLES_PER_SIZE]");
    }
    const [code, binary] = await Promise.all([fs.realpath(codePath), fs.realpath(binaryPath)]);
    const destination = path.join(repository, "target", "vscode-benchmark");
    await fs.mkdir(destination, { recursive: true });
    const output = await fs.realpath(destination);
    if (output !== path.join(await fs.realpath(repository), "target", "vscode-benchmark")) {
        throw new Error("Benchmark output must be inside the repository's target directory.");
    }
    const timestamp = new Date().toISOString();
    const reportPath = path.join(output, `baseline-${timestamp.replace(/[:.]/g, "-")}.json`);
    const report = {
        timestamp, os: os.release(), platform: process.platform, arch: os.arch(),
        cpu: os.cpus()[0]?.model, logicalCpus: os.cpus().length, ramBytes: os.totalmem(),
        launcherNode: process.version, sizes, casesPerFile, samplesPerSize: samples,
        binarySha256: createHash("sha256").update(await fs.readFile(binary)).digest("hex"),
        samples: [],
    };
    for (const cases of sizes) {
        for (let repetition = 1; repetition <= samples; repetition++) {
            const result = await sample(output, code, binary, cases);
            report.samples.push({ cases, repetition, ...result });
            await fs.writeFile(reportPath, JSON.stringify(report, null, 2) + "\n");
            console.log(`${cases} cases, ${repetition}/${samples}: ${JSON.stringify(result)}`);
        }
        const group = report.samples.filter((entry) => entry.cases === cases);
        const medians = ["activationMs", "firstStatusMs", "refreshAfterWriteMs", "cliWriteMs", "writeToStatusMs"]
            .map((metric) => `${metric}=${median(group.map((entry) => entry[metric])).toFixed(1)}`);
        console.log(`${cases} cases, medians (ms): ${medians.join(", ")}`);
    }
    console.log(`Raw samples: ${reportPath}`);
}

main().catch((error) => {
    console.error(error.message.slice(-4_000));
    if (error.stdout) console.error(error.stdout.slice(-2_000));
    if (error.stderr) console.error(error.stderr.slice(-2_000));
    process.exitCode = 1;
});
