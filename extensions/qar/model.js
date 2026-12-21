const crypto = require("node:crypto");
const path = require("node:path");

const labels = {
    passed: "Passed",
    failed: "Failed",
    skipped: "Skipped",
    blocked: "Blocked",
    not_run: "Not run",
    outside: "Outside run",
    unresolved: "Unresolved",
};

function fingerprint(text) {
    return crypto.createHash("sha256").update(text.replace(/\r\n?/g, "\n"), "utf8").digest("hex");
}

function filesystemPath(file) {
    if (file.startsWith("\\\\?\\UNC\\")) {
        return "\\\\" + file.slice(8);
    }
    return file.startsWith("\\\\?\\") ? file.slice(4) : file;
}

function fileKey(file) {
    const normalized = path.normalize(filesystemPath(file));
    return process.platform === "win32" ? normalized.toLowerCase() : normalized;
}

function workspaceModel(index, data) {
    const root = filesystemPath(index.repository_root);
    const managedRoot = path.join(root, ...index.managed_directory.split("/"));
    const members = new Map(data.cases.map((member) => [member.id, member]));
    const occurrences = new Set();
    const ambiguous = new Set();
    const files = new Map();

    for (const file of index.files) {
        const absolute = path.join(managedRoot, ...file.path.split("/"));
        const rows = file.cases.map((row) => {
            if (row.id !== null) {
                occurrences.add(row.id);
            }
            const member = members.get(row.id);
            if (row.identity !== "assigned") {
                if (member) {
                    ambiguous.add(row.id);
                }
                const reason = {
                    duplicate: "Duplicate case ID",
                    invalid: "Invalid case ID",
                    missing: "Missing case ID",
                }[row.identity];
                return { range: row.range, status: "unresolved", message: reason };
            }
            if (!member) {
                return { range: row.range, status: "outside", message: labels.outside };
            }
            const status = member.result?.status ?? "not_run";
            return { range: row.range, status, message: `Case ${member.id} · ${labels[status]}` };
        });
        files.set(fileKey(absolute), { ...file, absolute, rows });
    }

    const absent = data.cases.filter((member) => !occurrences.has(member.id));
    return {
        run: data.run,
        members,
        files,
        managedRoot,
        root,
        absenceReliable: index.absence_reliable,
        orphaned: index.absence_reliable ? absent : [],
        unresolved: data.cases.filter((member) =>
            ambiguous.has(member.id) || (!index.absence_reliable && !occurrences.has(member.id)),
        ),
    };
}

module.exports = { labels, fingerprint, filesystemPath, fileKey, workspaceModel };
