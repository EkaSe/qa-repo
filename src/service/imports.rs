//! Whole-run import, verified against immutable Git content before any writes.
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use super::catalogs::{self as local_runs, ApiError, failure, storage};
use crate::{AcceptedCatalog, RunState, portable::Bundle};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    pub archive: Bundle,
    pub revision: Option<String>,
    /// None means the destination must be absent. Otherwise this is the exact
    /// fingerprint explicitly reviewed for whole-run replacement.
    pub expected_destination: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportPreview {
    pub id: Uuid,
    pub commit_id: String,
    pub incoming_fingerprint: String,
    pub destination_fingerprint: Option<String>,
    pub destination_state: Option<RunState>,
    pub identical: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportOutcome {
    pub id: Uuid,
    pub commit_id: String,
    pub fingerprint: String,
    pub changed: bool,
}

fn invalid() -> ApiError {
    failure(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_archive",
        "Archive contents, index, timestamps, or results are invalid",
    )
}
fn changed() -> ApiError {
    failure(
        StatusCode::CONFLICT,
        "destination_changed",
        "Destination differs from the reviewed state; preview and explicitly confirm again",
    )
}
fn closed() -> ApiError {
    failure(
        StatusCode::CONFLICT,
        "run_closed",
        "Closed database runs cannot be replaced",
    )
}

struct Prepared {
    archive: Bundle,
    catalog: AcceptedCatalog,
    managed: String,
}

async fn prepare(
    pool: &PgPool,
    project: Uuid,
    request: ImportRequest,
) -> Result<Prepared, ApiError> {
    let current = local_runs::project(pool, project).await?;
    tokio::task::spawn_blocking(move || {
        let mut archive = request.archive;
        archive.validate().map_err(|_| invalid())?;
        let revision = request.revision.as_deref().unwrap_or(&archive.manifest.commit_id);
        // Resolve exactly once in the registered repository; no fetch, checkout,
        // working-file fallback, or accepted-branch requirement.
        let (catalog, managed) = local_runs::load(std::path::Path::new(&current.repository_path), revision)?;
        let verified = Bundle::from_accepted(&catalog, &managed).map_err(|_| invalid())?;
        let mut documents = archive.manifest.documents.clone();
        let mut cases = archive.manifest.cases.clone();
        documents.sort_by(|a,b| a.path.cmp(&b.path));
        cases.sort_by(|a,b| a.id.cmp(&b.id));
        if archive.manifest.managed_directory != managed
            || documents != verified.manifest.documents
            || cases != verified.manifest.cases
            || archive.sources != verified.sources {
            return Err(failure(StatusCode::UNPROCESSABLE_ENTITY, "source_mismatch", "Archive must exactly match the selected commit's complete managed catalog; run-specific changes are not supported"));
        }
        if archive.manifest.commit_id != catalog.commit_id() {
            if archive.manifest.origin_commit_id.is_none() {
                archive.manifest.origin_commit_id = Some(archive.manifest.commit_id.clone());
            }
            archive.manifest.commit_id = catalog.commit_id().into();
        }
        // PostgreSQL stores microseconds. Canonicalize before fingerprinting and
        // storage, so an identical re-import remains a no-op.
        let normalize = |value: &str| -> Result<String, ApiError> {
            Ok(chrono::DateTime::parse_from_rfc3339(value).map_err(|_| invalid())?
                .with_timezone(&chrono::Utc).to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
        };
        archive.manifest.created_at = normalize(&archive.manifest.created_at)?;
        archive.manifest.closed_at = archive.manifest.closed_at.as_deref().map(normalize).transpose()?;
        Ok(Prepared {archive, catalog, managed})
    }).await.map_err(|_| failure(StatusCode::INTERNAL_SERVER_ERROR, "worker_failed", "Import verification worker failed"))?
}

pub async fn preview(
    pool: &PgPool,
    project: Uuid,
    request: ImportRequest,
) -> Result<ImportPreview, ApiError> {
    let prepared = prepare(pool, project, request).await?;
    let archive = prepared.archive;
    let incoming_fingerprint = archive.fingerprint().map_err(|_| invalid())?;
    let owner: Option<Uuid> = sqlx::query_scalar("SELECT project_id FROM runs WHERE id=$1")
        .bind(archive.manifest.id)
        .fetch_optional(pool)
        .await
        .map_err(storage)?;
    if owner.is_some_and(|owner| owner != project) {
        return Err(failure(
            StatusCode::CONFLICT,
            "run_project_conflict",
            "Run ID already belongs to another project",
        ));
    }
    let (destination_fingerprint, destination_state) = if owner.is_some() {
        let run = local_runs::read_run(pool, project, archive.manifest.id).await?;
        let bundle = Bundle::try_from(&run).map_err(|_| invalid())?;
        (
            Some(bundle.fingerprint().map_err(|_| invalid())?),
            Some(run.state),
        )
    } else {
        (None, None)
    };
    let identical = destination_fingerprint.as_deref() == Some(&incoming_fingerprint);
    Ok(ImportPreview {
        id: archive.manifest.id,
        commit_id: archive.manifest.commit_id,
        incoming_fingerprint,
        destination_fingerprint,
        destination_state,
        identical,
    })
}

pub async fn import(
    pool: &PgPool,
    project: Uuid,
    mut request: ImportRequest,
) -> Result<ImportOutcome, ApiError> {
    let expected = request.expected_destination.take();
    let Prepared {
        archive,
        catalog,
        managed,
    } = prepare(pool, project, request).await?;
    let fingerprint = archive.fingerprint().map_err(|_| invalid())?;
    let m = &archive.manifest;
    let mut tx = pool.begin().await.map_err(storage)?;
    // Same project lock/order as catalog materialization. Result writes/closure
    // share the run lock below; no check-then-write window survives confirmation.
    sqlx::query("SELECT id FROM projects WHERE id=$1 FOR UPDATE")
        .bind(project)
        .fetch_one(&mut *tx)
        .await
        .map_err(storage)?;
    let owner: Option<(Uuid, bool)> =
        sqlx::query_as("SELECT project_id,closed_at IS NOT NULL FROM runs WHERE id=$1 FOR UPDATE")
            .bind(m.id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(storage)?;
    if let Some((owner, is_closed)) = owner {
        if owner != project {
            return Err(failure(
                StatusCode::CONFLICT,
                "run_project_conflict",
                "Run ID already belongs to another project",
            ));
        }
        let saved = local_runs::read_run_tx(&mut tx, project, m.id).await?;
        let current = Bundle::try_from(&saved)
            .map_err(|_| invalid())?
            .fingerprint()
            .map_err(|_| invalid())?;
        if current == fingerprint {
            return Ok(ImportOutcome {
                id: m.id,
                commit_id: m.commit_id.clone(),
                fingerprint,
                changed: false,
            });
        }
        if is_closed {
            return Err(closed());
        }
        if expected.as_deref() != Some(&current) {
            return Err(changed());
        }
    } else if expected.is_some() {
        return Err(changed());
    }
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM catalogs WHERE project_id=$1 AND commit_id=$2 AND index_version=$3",
    )
    .bind(project)
    .bind(&m.commit_id)
    .bind(local_runs::INDEX_VERSION)
    .fetch_optional(&mut *tx)
    .await
    .map_err(storage)?;
    let source = match existing {
        Some(id) => id,
        None => local_runs::insert_catalog(&mut tx, project, &catalog, &managed).await?,
    };
    if owner.is_some() {
        sqlx::query("DELETE FROM run_results WHERE run_id=$1")
            .bind(m.id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        sqlx::query("UPDATE runs SET starting_catalog_id=$1,created_at=$2::timestamptz,closed_at=$3::timestamptz,origin_commit_id=$4,name=$7 WHERE id=$5 AND project_id=$6")
            .bind(source).bind(&m.created_at).bind(&m.closed_at).bind(&m.origin_commit_id).bind(m.id).bind(project).bind(&m.name).execute(&mut *tx).await.map_err(storage)?;
    } else {
        // UUID conflict in another project can race our earlier lookup. Never
        // mutate that row; ON CONFLICT turns it into an explicit conflict.
        let inserted = sqlx::query("INSERT INTO runs (id,project_id,starting_catalog_id,created_at,closed_at,origin_commit_id,name) VALUES ($1,$2,$3,$4::timestamptz,$5::timestamptz,$6,$7) ON CONFLICT (id) DO NOTHING")
            .bind(m.id).bind(project).bind(source).bind(&m.created_at).bind(&m.closed_at).bind(&m.origin_commit_id).bind(&m.name).execute(&mut *tx).await.map_err(storage)?;
        if inserted.rows_affected() != 1 {
            return Err(changed());
        }
    }
    for result in &m.results {
        sqlx::query("INSERT INTO run_results (run_id,catalog_id,case_id,status,details,revision,attribution) VALUES ($1,$2,$3,$4,$5::json,$6,$7::json)")
            .bind(m.id).bind(source).bind(&result.case_id).bind(result.status.as_str())
            .bind(result.details.as_ref().map(serde_json::Value::to_string)).bind(result.revision as i64).bind(result.attribution.as_ref().map(serde_json::to_string).transpose().map_err(|_|invalid())?)
            .execute(&mut *tx).await.map_err(storage)?;
    }
    tx.commit().await.map_err(storage)?;
    Ok(ImportOutcome {
        id: m.id,
        commit_id: m.commit_id.clone(),
        fingerprint,
        changed: true,
    })
}
