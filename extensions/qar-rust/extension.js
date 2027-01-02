const { execFile } = require("node:child_process");
const path = require("node:path");
const { promisify } = require("node:util");
const vscode = require("vscode");

const execute = promisify(execFile);

function activate(context) {
    const binary = context.asAbsolutePath(path.join("bin",
        process.platform === "win32" ? "qar-rust-discover.exe" : "qar-rust-discover"));
    async function discover(repositoryRoot, selection) {
        if (!vscode.workspace.isTrusted || typeof repositoryRoot !== "string" || !path.isAbsolute(repositoryRoot)) {
            throw new Error("qar rust needs a trusted local checkout.");
        }
        try {
            const { stdout } = await execute(binary, [repositoryRoot, selection], {
                timeout: 15_000, windowsHide: true, maxBuffer: 8 * 1024 * 1024,
            });
            return JSON.parse(stdout);
        } catch (error) {
            throw new Error(error.stderr?.trim() || "The qar rust discovery helper could not complete.");
        }
    }
    context.subscriptions.push(
        vscode.commands.registerCommand("qarRust.discoverTests", ({ repositoryRoot, caseId }) => {
            if (typeof caseId !== "string" || !/^[1-9][0-9]*$/.test(caseId)) {
                throw new Error("qar rust needs an assigned case ID.");
            }
            return discover(repositoryRoot, caseId);
        }),
        vscode.commands.registerCommand("qarRust.indexTests", ({ repositoryRoot }) => discover(repositoryRoot, "--all")),
    );
}

module.exports = { activate };
