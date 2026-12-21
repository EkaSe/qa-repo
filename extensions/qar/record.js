const { QarError } = require("./cli");
const { workspaceModel } = require("./model");

function captureTarget(model, fileKey, line, sha256) {
    if (model.run.state !== "open") {
        throw new QarError("run_closed", "This run is closed.");
    }
    const file = model.files.get(fileKey);
    if (!file || file.sha256 !== sha256) {
        throw new QarError("source_changed", "Save and refresh this managed Markdown file before recording a result.");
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
    if (member.result !== null) {
        throw new QarError("result_exists", "This case already has a saved result.");
    }
    return { runId: model.run.id, caseId: row.id, fileKey, line, sha256 };
}

async function recordFirstResult(call, target, status, isCurrent) {
    const [index, run] = await Promise.all([
        call(["catalog", "index"]),
        call(["run", "cases", target.runId, "--id", target.caseId]),
    ]);
    if (!isCurrent()) {
        return;
    }
    const current = captureTarget(workspaceModel(index, run), target.fileKey, target.line, target.sha256);
    if (current.caseId !== target.caseId || current.runId !== target.runId) {
        throw new QarError("source_changed", "The selected case changed. Refresh and try again.");
    }

    try {
        return await call([
            "result", "record", target.runId, target.caseId,
            "--status", status, "--execution-source", "manual",
        ]);
    } catch (error) {
        if (error instanceof QarError && error.code) {
            throw error;
        }
        throw new QarError("save_unconfirmed", "qar could not confirm the save. Check the refreshed result before trying again.");
    }
}

module.exports = { captureTarget, recordFirstResult };
