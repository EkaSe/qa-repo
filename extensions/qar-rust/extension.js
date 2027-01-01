const { execFile } = require("node:child_process");
const path = require("node:path");
const { promisify } = require("node:util");
const vscode = require("vscode");

const execute = promisify(execFile);

function activate(context) {
    const binary = context.asAbsolutePath(path.join("bin",
        process.platform === "win32" ? "qar-rust-discover.exe" : "qar-rust-discover"));
    context.subscriptions.push(vscode.commands.registerCommand("qarRust.discoverTests",
        async ({ repositoryRoot, caseId }) => {
            if (!vscode.workspace.isTrusted || !path.isAbsolute(repositoryRoot) || typeof caseId !== "string"
                || !/^[1-9][0-9]*$/.test(caseId)) {
                throw new Error("QAR Rust needs a trusted local checkout and an assigned case ID.");
            }
            try {
                const { stdout } = await execute(binary, [repositoryRoot, caseId], {
                    timeout: 15_000, windowsHide: true,
                });
                return JSON.parse(stdout);
            } catch (error) {
                throw new Error(error.stderr?.trim() || "The QAR Rust discovery helper could not complete.");
            }
        }));
}

module.exports = { activate };
