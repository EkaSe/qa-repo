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

function exportFilename(run) {
    const portable = (run.name ?? "").normalize("NFC").replace(/[<>:"/\\|?*\s\p{Cc}]+/gu, " ")
        .replace(/^[.\s]+/u, "");
    // At most 240 UTF-8 bytes for the title leaves room for the prefix and extension.
    const title = Array.from(portable).slice(0, 60).join("").replace(/[.\s]+$/u, "");
    return `qar-run-${title || run.id}.json`;
}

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

function isCatalogDocument(index, file) {
    if (!index) return path.extname(file) === ".md" || path.basename(file) === "qar.toml";
    const root = filesystemPath(index.repository_root);
    return fileKey(file) === fileKey(path.join(root, "qar.toml")) ||
        (path.extname(file) === ".md" && inside(path.join(root, index.managed_directory), file));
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
    const members = new Map(data.cases.filter((member) => member.included !== false).map((member) => [member.id, member]));
    const excluded = new Map(data.cases.filter((member) => member.included === false).map((member) => [member.id, member]));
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
                return { range: row.comment_range ?? row.range, status: "unresolved", message: reason };
            }
            if (!member) {
                return { range: row.comment_range ?? row.range, status: "outside", message: labels.outside };
            }
            const status = member.result?.status ?? "not_run";
            locations.push({
                id: member.id, label: member.label, path: file.path, absolute, status, range: row.range,
            });
            const text = [`Case ${member.id}`, ...resultFields(member.result).map(([field, value]) => `${field}: ${value}`)];
            return { range: row.comment_range ?? row.range, status, message: text.join("\n") };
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
        excluded,
        files,
        locations,
        managedRoot,
        root,
        absenceReliable: index.absence_reliable,
        orphaned: index.absence_reliable ? absent.filter((member) => member.included !== false) : [],
        unresolved: data.cases.filter((member) =>
            member.included !== false && (ambiguous.has(member.id) || (!index.absence_reliable && !occurrences.has(member.id))),
        ),
    };
}

function filterCases(snapshot, filter) {
    const locations = new Map(snapshot.locations.map((location) => [location.id, location]));
    const rows = [...snapshot.members.values()].map((member) => ({
        ...member, included: true, location: locations.get(member.id),
    }));
    for (const file of snapshot.files.values()) {
        for (const row of file.cases) {
            if (!["assigned", "missing"].includes(row.identity) || snapshot.members.has(row.id)) continue;
            const member = snapshot.excluded.get(row.id);
            rows.push({ id: row.id, key: `${file.path}:${row.case_index ?? row.range.start.line}`,
                label: member?.label ?? row.label ?? (row.id ? `Case ${row.id}` : "Unassigned case"), included: false,
                result: member?.result ?? null,
                location: { absolute: file.absolute, path: file.path, range: row.comment_range ?? row.range,
                    caseIndex: row.case_index, sha256: file.sha256 },
            });
        }
    }
    const located = new Set(rows.map((row) => row.id));
    for (const member of snapshot.excluded.values()) {
        if (!located.has(member.id)) rows.push({ ...member, included: false });
    }
    return rows.filter((row) => filter === "all" ||
        (filter === "outside" ? !row.included : row.included && row.result?.execution_source === filter));
}

function rebaseRange(range, changes) {
    let { start, end } = range;
    const compare = (left, right) => left.line - right.line || left.character - right.character;
    for (const change of [...changes].sort((a, b) => compare(b.range.start, a.range.start))) {
        const from = change.range.start;
        const to = change.range.end;
        if (compare(from, end) < 0 && compare(to, start) > 0) return;
        const lines = change.text.split(/\r\n|\r|\n/);
        const lastLine = from.line + lines.length - 1;
        const lastColumn = (lines.length === 1 ? from.character : 0) + lines.at(-1).length;
        const move = (position) => {
            if (compare(position, to) < 0) return position;
            return position.line === to.line
                ? { line: lastLine, character: lastColumn + position.character - to.character }
                : { line: position.line + lastLine - to.line, character: position.character };
        };
        start = move(start);
        end = move(end);
    }
    return { start, end };
}

function closeAdvice(status, unsaved = 0) {
    const warnings = [];
    if (!status.run.commit_id) warnings.push("This run has no bound Git commit. Bind an existing commit to associate it with the run.");
    if (status.git_error) warnings.push(`Git state could not be checked. ${status.git_error}`);
    else {
        if (!status.head) warnings.push("The repository has no current commit. Create a commit in Git before binding.");
        if (status.dirty) warnings.push("The checkout has uncommitted changes, including staged or untracked files. Commit or resolve them in Git before binding.");
        if (status.head && status.run.commit_id && status.head !== status.run.commit_id) {
            warnings.push("Local HEAD differs from the run's bound commit. Update the binding or return to Git to review the changes.");
        }
    }
    if (unsaved) warnings.push(`${unsaved} editor document(s) in this checkout have unsaved changes. Save them before binding.`);
    return { warnings, canBind: !!status.head && status.dirty === false && !status.git_error && !unsaved &&
        status.head !== status.run.commit_id };
}

module.exports = {
    labels, fingerprint, filesystemPath, fileKey, workspaceModel, inside, bufferOverlays, detailIds, nextOutstanding, savedCase,
    resultFields, recentCaseHistory, recentHistoryLimit, exportFilename,
    filterCases, rebaseRange,
    closeAdvice,
    isCatalogDocument,
};
