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
const recentHistoryLimit = 10;

function resultFields(result) {
    const fields = [["Status", labels[result?.status ?? "not_run"]]];
    if (result?.execution_source) fields.push(["Execution source", result.execution_source]);
    if (result?.attribution?.writer?.name) fields.push(["Last writer", result.attribution.writer.name]);
    if (result?.attribution?.updated_at) fields.push(["Updated", result.attribution.updated_at]);
    if (typeof result?.details?.comment === "string" && result.details.comment) {
        fields.push(["Comment", result.details.comment]);
    }
    return fields;
}

async function recentCaseHistory(read, caseId, currentRunId) {
    const { runs } = await read(["run", "list", "--state", "closed"]);
    const entries = [];
    for (const run of runs.filter(({ id }) => id !== currentRunId).slice(0, recentHistoryLimit)) {
        const { cases } = await read(["run", "cases", run.id, "--id", caseId]);
        const member = cases.find(({ id }) => id === caseId);
        if (member) entries.push({ run, member });
    }
    return entries;
}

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

function inside(directory, file) {
    const relative = path.relative(fileKey(directory), fileKey(file));
    return !!relative && relative !== ".." && !relative.startsWith(".." + path.sep) && !path.isAbsolute(relative);
}

function bufferOverlays(index, dirty) {
    const root = path.join(filesystemPath(index.repository_root), index.managed_directory);
    return Object.fromEntries(index.files.flatMap((file) => {
        const document = dirty.get(fileKey(path.join(root, ...file.path.split("/"))));
        return document ? [[file.path, document.getText()]] : [];
    }));
}

function detailIds(index, root, visible) {
    return [...new Set(index.files.flatMap((file) =>
        visible.has(fileKey(path.join(root, ...file.path.split("/"))))
            ? file.cases.filter((entry) => entry.identity === "assigned").map((entry) => entry.id) : [],
    ))];
}

function savedCase(index, root, file, id) {
    return index.absence_reliable && index.files.some((entry) =>
        fileKey(path.join(root, ...entry.path.split("/"))) === file &&
        entry.cases.some((row) => row.id === id && row.identity === "assigned"),
    );
}

function nextOutstanding(locations, currentFile, line, direction) {
    const candidates = locations.filter((location) => location.status === "not_run");
    const ordered = direction === 1 ? candidates : candidates.reverse();
    return ordered.find((location) => {
        const key = fileKey(location.absolute);
        return currentFile && (key === currentFile
            ? direction * (location.range.start.line - line) > 0
            : direction * key.localeCompare(currentFile) > 0);
    }) ?? ordered[0];
}

function workspaceModel(index, data) {
    const root = filesystemPath(index.repository_root);
    const managedRoot = path.join(root, ...index.managed_directory.split("/"));
    const members = new Map(data.cases.map((member) => [member.id, member]));
    const occurrences = new Set();
    const ambiguous = new Set();
    const files = new Map();
    const locations = [];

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
            locations.push({
                id: member.id, label: member.label, path: file.path, absolute, status, range: row.range,
            });
            const text = [`Case ${member.id}`, ...resultFields(member.result).map(([field, value]) => `${field}: ${value}`)];
            return { range: row.range, status, message: text.join("\n") };
        });
        files.set(fileKey(absolute), { ...file, absolute, rows });
    }

    const absent = data.cases.filter((member) => !occurrences.has(member.id));
    locations.sort((left, right) => fileKey(left.absolute).localeCompare(fileKey(right.absolute)) ||
        left.range.start.line - right.range.start.line);
    return {
        run: data.run,
        executionSources: data.execution_sources,
        members,
        files,
        locations,
        managedRoot,
        root,
        absenceReliable: index.absence_reliable,
        orphaned: index.absence_reliable ? absent : [],
        unresolved: data.cases.filter((member) =>
            ambiguous.has(member.id) || (!index.absence_reliable && !occurrences.has(member.id)),
        ),
    };
}

module.exports = {
    labels, fingerprint, filesystemPath, fileKey, workspaceModel, inside, bufferOverlays, detailIds, nextOutstanding, savedCase,
    resultFields, recentCaseHistory, recentHistoryLimit,
};
