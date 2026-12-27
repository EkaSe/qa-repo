const { QarError } = require("./cli");
const { workspaceModel } = require("./model");

function ensureCurrent(isCurrent) {
    if (!isCurrent()) {
        throw new QarError("action_cancelled", "The selected case, run or catalog changed. The result was not saved. Review it and try again.");
    }
}

function captureCase(model, fileKey, line, sha256) {
    if (model.run.state !== "open") {
        throw new QarError("run_closed", "This run is closed.");
    }
    const file = model.files.get(fileKey);
    if (!file || file.sha256 !== sha256) {
        throw new QarError("source_changed", "Refresh qar and place the cursor on a case in a managed Markdown file.");
    }
    const row = file.cases.find((entry) => entry.range.start.line === line);
    if (row?.identity !== "assigned") {
        throw new QarError("invalid_case", "Place the cursor on a case checkbox row with a unique ID.");
    }
    if (!model.absenceReliable) {
        throw new QarError("invalid_catalog", "Fix the catalog metadata errors in Problems and refresh before recording a result.");
    }

    const member = model.members.get(row.id);
    if (!member) {
        throw new QarError("unknown_case", "This case is outside the active run.");
    }
    return { runId: model.run.id, caseId: row.id, fileKey, line, sha256, result: member.result };
}

function captureTarget(...args) {
    const target = captureCase(...args);
    if (target.result !== null) {
        throw new QarError("result_exists", "This case already has a saved result.");
    }
    return target;
}

function captureExistingTarget(...args) {
    const target = captureCase(...args);
    if (target.result === null) {
        throw new QarError("result_missing", "Record an outcome for this case before editing it.");
    }
    return target;
}

async function recheckTarget(call, target, isCurrent) {
    ensureCurrent(isCurrent);
    const [index, run] = await Promise.all([
        call(["catalog", "index"]),
        call(["run", "cases", target.runId, "--id", target.caseId]),
    ]);
    ensureCurrent(isCurrent);
    const current = captureCase(workspaceModel(index, run), target.fileKey, target.line, target.sha256);
    if (current.caseId !== target.caseId || current.runId !== target.runId) {
        throw new QarError("source_changed", "The selected case changed. Refresh and try again.");
    }

    return current;
}

async function submit(call, args) {
    try {
        return await call(args);
    } catch (error) {
        if (error instanceof QarError && error.code) {
            throw error;
        }
        throw new QarError("save_unconfirmed", "qar could not confirm the save. Check the refreshed result before trying again.");
    }
}

async function recordFirstResult(call, target, status, isCurrent) {
    const current = await recheckTarget(call, target, isCurrent);
    if (current.result !== null) {
        throw new QarError("result_exists", "This case already has a saved result.");
    }
    return submit(call, [
        "result", "record", target.runId, target.caseId,
        "--status", status, "--execution-source", "manual",
    ]);
}

async function editExistingResult(call, target, edit, isCurrent) {
    const current = await recheckTarget(call, target, isCurrent);
    const revision = target.result.revision;
    if (current.result?.revision !== revision) {
        throw new QarError("revision_conflict", "This result changed while you were editing.");
    }

    const expected = [target.runId, target.caseId, "--expected-revision", revision];
    if (edit.kind === "comment") {
        const change = edit.comment === null ? ["--clear"] : ["--comment", edit.comment];
        return submit(call, ["result", "comment", ...expected, ...change]);
    }
    if (edit.status === "not_run") {
        return submit(call, ["result", "reset", ...expected]);
    }
    return submit(call, ["result", "set-status", ...expected, "--status", edit.status, "--execution-source", "manual"]);
}

module.exports = { captureTarget, captureExistingTarget, recordFirstResult, editExistingResult, ensureCurrent };
