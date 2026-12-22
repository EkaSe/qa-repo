const { execFile } = require("node:child_process");
const fs = require("node:fs/promises");
const { constants } = require("node:fs");
const path = require("node:path");
const { promisify } = require("node:util");

const runProcess = promisify(execFile);

class QarError extends Error {
    constructor(code, message) {
        super(message);
        this.code = code;
    }
}

async function executable(configured, bundled) {
    if (configured) {
        if (!path.isAbsolute(configured)) {
            throw new Error("Set qar.executablePath to an absolute executable path.");
        }
        await fs.access(configured, constants.X_OK).catch(() => {
            throw new Error("The executable in qar.executablePath is unavailable.");
        });
        return configured;
    }

    if (bundled) {
        try {
            if ((await fs.stat(bundled)).isFile()) {
                await fs.access(bundled, constants.X_OK);
                return bundled;
            }
        } catch (error) {
            if (error.code !== "ENOENT") {
                throw new Error("The qar binary bundled with this extension is unavailable.");
            }
        }
    }

    const filename = process.platform === "win32" ? "qar.exe" : "qar";
    for (const directory of (process.env.PATH ?? "").split(path.delimiter)) {
        const absolute = directory.replace(/^"(.*)"$/, "$1");
        if (!path.isAbsolute(absolute)) {
            continue;
        }
        const candidate = path.join(absolute, filename);
        try {
            if ((await fs.stat(candidate)).isFile()) {
                await fs.access(candidate, constants.X_OK);
                return candidate;
            }
        } catch {
            // Continue searching the remaining PATH entries.
        }
    }
    throw new Error("qar was not found on PATH. Install qar or set qar.executablePath.");
}

async function invoke(configured, root, args, signal, input, bundled) {
    const binary = await executable(configured, bundled);
    let response;
    try {
        const pending = runProcess(binary, [...args, "--repo-root", root, "--format", "json"], {
            cwd: root,
            signal,
            windowsHide: true,
            timeout: 20000,
            maxBuffer: 32 * 1024 * 1024,
        });
        if (input !== undefined) {
            pending.child.stdin.on("error", () => {});
            pending.child.stdin.end(JSON.stringify(input));
        }
        response = await pending;
    } catch (error) {
        if (error.name === "AbortError") {
            throw error;
        }
        let reported;
        try {
            const report = JSON.parse(error.stderr || error.stdout);
            if (args[0] === "catalog" && report.command !== "catalog index") {
                reported = {
                    code: "unsupported_cli",
                    message: "This qar executable does not support catalog index. Build or install the preview version.",
                };
            } else {
                reported = report.error ?? report.errors?.[0];
            }
        } catch {
            // Older clients and process launch failures can return plain text.
        }
        throw new QarError(reported?.code, reported?.message || error.stderr?.trim() || "The qar command did not complete.");
    }

    const report = JSON.parse(response.stdout);
    if (args[0] === "fix" && report.report_version === 1 && report.command === "fix" && report.result) {
        return report.result;
    }
    if (report.schema_version !== 1 || report.command !== args.slice(0, 2).join(" ") || !report.result) {
        throw new Error("Unexpected qar response. Build or install a version with catalog index support.");
    }
    return report.result;
}

module.exports = { invoke, QarError };
