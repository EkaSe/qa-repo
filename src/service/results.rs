//! Current ID-only results and run closure. The run-row lock coordinates every
//! mutation across clients; immutable catalog rows are never changed.
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::catalogs::{self as local_runs, ApiError, StoredRun, failure, missing, storage};
use crate::{ResultStatus, local_identity::Attribution};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordResult {
    pub status: ResultStatus,
    pub details: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverwriteResult {
    pub status: ResultStatus,
    pub details: Option<Value>,
    pub expected_revision: i64,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct StoredResult {
    pub case_id: String,
    pub status: ResultStatus,
    pub details: Option<Value>,
    pub revision: i64,
    pub execution_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<Attribution>,
}

fn invalid(message: &'static str) -> ApiError {
    failure(StatusCode::BAD_REQUEST, "invalid_result", message)
}

pub(crate) fn identity_error(error: crate::portable::Error) -> ApiError {
    failure(
        StatusCode::BAD_REQUEST,
        error.code,
        "Configure identity with qar config identity --from-git or --name NAME --email EMAIL; check the user configuration",
    )
}
fn conflict(code: &'static str, message: &'static str) -> ApiError {
    failure(StatusCode::CONFLICT, code, message)
}

fn policy_error(error: crate::RunError) -> ApiError {
    match error {
        crate::RunError::Closed => conflict("run_closed", "Closed runs cannot be changed"),
        crate::RunError::UnknownCase(_) => failure(
            StatusCode::NOT_FOUND,
            "unknown_case",
            "Case is not in this run",
        ),
        crate::RunError::ResultExists { .. } => conflict(
            "result_exists",
            "Result already exists; use explicit overwrite with its current revision",
        ),
        crate::RunError::ResultMissing => {
            conflict("result_missing", "No result exists to overwrite")
        }
        crate::RunError::RevisionConflict { .. } => conflict(
            "revision_conflict",
            "Result revision is outdated; read the current result before overwriting",
        ),
        crate::RunError::RevisionExhausted => conflict(
            "revision_exhausted",
            "Result revision cannot be incremented",
        ),
    }
}

async fn lock_open_run(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    run: Uuid,
) -> Result<Uuid, ApiError> {
    let row: Option<(Uuid,bool)> = sqlx::query_as("SELECT starting_catalog_id, closed_at IS NOT NULL FROM runs WHERE id=$1 AND project_id=$2 FOR UPDATE")
        .bind(run).bind(project).fetch_optional(&mut **tx).await.map_err(storage)?;
    let (catalog, closed) = row.ok_or_else(missing)?;
    crate::result_policy::writable(
        if closed {
            crate::RunState::Closed
        } else {
            crate::RunState::Open
        },
        true,
        "",
    )
    .map_err(policy_error)?;
    Ok(catalog)
}

pub async fn record(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    case: &str,
    request: RecordResult,
) -> Result<StoredResult, ApiError> {
    record_attributed(pool, project, run, case, request, None).await
}
pub async fn record_attributed(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    case: &str,
    request: RecordResult,
    attribution: Option<Attribution>,
) -> Result<StoredResult, ApiError> {
    write(pool, project, run, case, request, None, attribution).await
}
pub async fn overwrite(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    case: &str,
    request: OverwriteResult,
) -> Result<StoredResult, ApiError> {
    overwrite_attributed(pool, project, run, case, request, None).await
}
pub async fn overwrite_attributed(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    case: &str,
    request: OverwriteResult,
    attribution: Option<Attribution>,
) -> Result<StoredResult, ApiError> {
    if request.expected_revision <= 0 {
        return Err(invalid("Expected revision must be positive"));
    }
    let expected = request.expected_revision;
    write(
        pool,
        project,
        run,
        case,
        RecordResult {
            status: request.status,
            details: request.details,
        },
        Some(expected),
        attribution,
    )
    .await
}
async fn write(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    case: &str,
    request: RecordResult,
    expected: Option<i64>,
    attribution: Option<Attribution>,
) -> Result<StoredResult, ApiError> {
    let RecordResult { status, details } = request;
    if let Some(value) = &attribution {
        value
            .validate()
            .map_err(|_| invalid("Invalid attribution"))?;
    }
    if !crate::identity::valid_id(case) {
        return Err(invalid(
            "Expected a positive decimal case ID without leading zeros",
        ));
    }
    let mut tx = pool.begin().await.map_err(storage)?;
    let catalog = lock_open_run(&mut tx, project, run).await?;
    let member: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM catalog_cases WHERE catalog_id=$1 AND case_id=$2)",
    )
    .bind(catalog)
    .bind(case)
    .fetch_one(&mut *tx)
    .await
    .map_err(storage)?;
    crate::result_policy::writable(crate::RunState::Open, member, case).map_err(policy_error)?;
    let previous: Option<i64> =
        sqlx::query_scalar("SELECT revision FROM run_results WHERE run_id=$1 AND case_id=$2")
            .bind(run)
            .bind(case)
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage)?;
    let revision = crate::result_policy::next_revision(
        previous.map(|value| value as u64),
        expected.map(|value| value as u64),
        i64::MAX as u64,
    )
    .map_err(policy_error)? as i64;
    // Opaque JSON, not JSONB: preserve all Serde JSON string values, including
    // escaped NUL. No SQL JSON operators or build-time database are needed.
    let serialized = details.as_ref().map(Value::to_string);
    let author = attribution
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| invalid("Invalid attribution"))?;
    if let Some(expected) = expected {
        let changed = sqlx::query("UPDATE run_results SET status=$1, details=$2::json, revision=$3, attribution=$7::json WHERE run_id=$4 AND case_id=$5 AND revision=$6")
            .bind(status.as_str()).bind(serialized).bind(revision).bind(run).bind(case).bind(expected).bind(&author).execute(&mut *tx).await.map_err(storage)?;
        if changed.rows_affected() != 1 {
            return Err(conflict(
                "revision_conflict",
                "Result revision changed; read the current result before overwriting",
            ));
        }
    } else {
        sqlx::query("INSERT INTO run_results (run_id,catalog_id,case_id,status,details,revision,attribution) VALUES ($1,$2,$3,$4,$5::json,$6,$7::json)")
            .bind(run).bind(catalog).bind(case).bind(status.as_str()).bind(serialized).bind(revision).bind(&author).execute(&mut *tx).await.map_err(storage)?;
    }
    crate::live_events::notify(&mut tx, project, run)
        .await
        .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    Ok(StoredResult {
        case_id: case.into(),
        status,
        details,
        revision,
        execution_version: "unknown".into(),
        attribution,
    })
}

pub async fn close(pool: &PgPool, project: Uuid, run: Uuid) -> Result<StoredRun, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    lock_open_run(&mut tx, project, run).await?;
    sqlx::query("UPDATE runs SET closed_at=clock_timestamp() WHERE id=$1")
        .bind(run)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    crate::live_events::notify(&mut tx, project, run)
        .await
        .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    local_runs::read_run(pool, project, run).await
}

type ResultRow = (String, String, Option<String>, i64, Option<String>);

pub(crate) async fn read_results(
    tx: &mut Transaction<'_, Postgres>,
    run: Uuid,
) -> Result<Vec<StoredResult>, ApiError> {
    let rows: Vec<ResultRow> = sqlx::query_as("SELECT case_id,status,details::text,revision,attribution::text FROM run_results WHERE run_id=$1 ORDER BY case_id COLLATE \"C\"")
        .bind(run).fetch_all(&mut **tx).await.map_err(storage)?;
    let mut results = Vec::new();
    for (case_id, status, details, revision, author) in rows {
        let attribution: Option<Attribution> = author
            .map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(|_| invalid("Invalid stored attribution"))?;
        if let Some(value) = &attribution {
            value
                .validate()
                .map_err(|_| invalid("Invalid stored attribution"))?;
        }
        let status = serde_json::from_value(Value::String(status)).map_err(|_| {
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "corrupt_result",
                "Stored result has an unsupported status",
            )
        })?;
        let details = details
            .map(|value| serde_json::from_str(&value))
            .transpose()
            .map_err(|_| {
                failure(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "corrupt_result",
                    "Stored result details are invalid JSON",
                )
            })?;
        results.push(StoredResult {
            case_id,
            status,
            details,
            revision,
            execution_version: "unknown".into(),
            attribution,
        });
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn result_requests_reject_unknown_status_and_execution_version_claims() {
        assert!(
            serde_json::from_str::<RecordResult>(
                r#"{"status":"passed","attribution":{"writer":"someone else"}}"#
            )
            .is_err()
        );
        assert!(serde_json::from_str::<RecordResult>(r#"{"status":"pending"}"#).is_err());
        assert!(
            serde_json::from_str::<RecordResult>(r#"{"status":"passed","tested_commit":"abc"}"#)
                .is_err()
        );
        assert!(serde_json::from_str::<OverwriteResult>(r#"{"status":"passed"}"#).is_err());
        let record: RecordResult =
            serde_json::from_str(r#"{"status":"blocked","details":{"comment":"setup missing"}}"#)
                .unwrap();
        assert_eq!(record.status, ResultStatus::Blocked);
    }
}
