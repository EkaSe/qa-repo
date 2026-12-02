//! Create-only run upload, verified against immutable Git content before writes.
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use super::catalogs::{self as local_runs, ApiError, failure, storage};
use crate::{AcceptedCatalog, portable::Bundle};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    pub archive: Bundle,
    pub revision: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportPreview {
    pub source_run_id: Uuid,
    pub commit_id: String,
    pub incoming_fingerprint: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ImportOutcome {
    pub id: Uuid,
    pub source_run_id: Uuid,
    pub commit_id: String,
    pub fingerprint: String,
}

fn invalid() -> ApiError {
    failure(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_archive",
        "Archive contents, index, timestamps, or results are invalid",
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
    let path = super::project_sources::local_path(&current)?.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut archive = request.archive;
        archive.validate().map_err(|_| invalid())?;
        let revision = request.revision.as_deref().unwrap_or(&archive.manifest.commit_id);
        // Resolve exactly once in the registered repository; no fetch, checkout,
        // working-file fallback, or accepted-branch requirement.
        let (catalog, managed) = local_runs::load(std::path::Path::new(&path), revision)?;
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
            archive.manifest.source_branch = None;
        }
        // PostgreSQL stores microseconds. Canonicalize before fingerprinting and
        // storage, so a subsequent export has the same normalized timestamps.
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
    Ok(ImportPreview {
        source_run_id: archive.manifest.id,
        commit_id: archive.manifest.commit_id,
        incoming_fingerprint,
    })
}

pub async fn import(
    pool: &PgPool,
    project: Uuid,
    request: ImportRequest,
) -> Result<ImportOutcome, ApiError> {
    let Prepared {
        mut archive,
        catalog,
        managed,
    } = prepare(pool, project, request).await?;
    let source_run_id = archive.manifest.id;
    archive.manifest.id = Uuid::new_v4();
    let fingerprint = archive.fingerprint().map_err(|_| invalid())?;
    let m = &archive.manifest;
    let mut tx = pool.begin().await.map_err(storage)?;
    // Serialize catalog materialization with other operations on this project.
    let remote: Option<String> =
        sqlx::query_scalar("SELECT repository_url FROM projects WHERE id=$1 FOR UPDATE")
            .bind(project)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage)?;
    if remote.is_some() {
        return Err(super::project_sources::pending());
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
    sqlx::query("INSERT INTO runs (id,project_id,starting_catalog_id,created_at,closed_at,origin_commit_id,name,source_branch) VALUES ($1,$2,$3,$4::timestamptz,$5::timestamptz,$6,$7,$8)")
        .bind(m.id).bind(project).bind(source).bind(&m.created_at).bind(&m.closed_at).bind(&m.origin_commit_id).bind(&m.name).bind(&m.source_branch).execute(&mut *tx).await.map_err(storage)?;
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
        source_run_id,
    })
}
