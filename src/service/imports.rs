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
    expected: local_runs::Project,
}

async fn prepare(
    pool: &PgPool,
    project: Uuid,
    root: Option<&std::path::Path>,
    request: ImportRequest,
) -> Result<Prepared, ApiError> {
    request.archive.validate().map_err(|_| invalid())?;
    let expected = local_runs::project(pool, project).await?;
    let revision = request
        .revision
        .clone()
        .unwrap_or_else(|| request.archive.manifest.commit_id.clone());
    let (catalog, managed) = if expected.repository_url.is_some() {
        let acquired = super::remote_runs::acquire(&expected, root, Some(revision)).await?;
        (acquired.catalog, acquired.managed_directory)
    } else {
        let path = super::project_sources::local_path(&expected)?.to_owned();
        tokio::task::spawn_blocking(move || {
            local_runs::load(std::path::Path::new(&path), &revision)
        })
        .await
        .map_err(|_| {
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "worker_failed",
                "Import verification worker failed",
            )
        })??
    };
    verify(expected, request.archive, catalog, managed)
}

fn verify(
    expected: local_runs::Project,
    mut archive: Bundle,
    catalog: AcceptedCatalog,
    managed: String,
) -> Result<Prepared, ApiError> {
    archive.validate().map_err(|_| invalid())?;
    let verified = Bundle::from_accepted(&catalog, &managed).map_err(|_| invalid())?;
    let mut documents = archive.manifest.documents.clone();
    let mut cases = archive.manifest.cases.clone();
    documents.sort_by(|a, b| a.path.cmp(&b.path));
    cases.sort_by(|a, b| a.id.cmp(&b.id));
    if archive.manifest.managed_directory != managed
        || documents != verified.manifest.documents
        || cases != verified.manifest.cases
        || archive.sources != verified.sources
    {
        return Err(failure(
            StatusCode::UNPROCESSABLE_ENTITY,
            "source_mismatch",
            "Archive must exactly match the selected commit's complete managed catalog; run-specific changes are not supported",
        ));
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
        Ok(chrono::DateTime::parse_from_rfc3339(value)
            .map_err(|_| invalid())?
            .with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Micros, true))
    };
    archive.manifest.created_at = normalize(&archive.manifest.created_at)?;
    archive.manifest.closed_at = archive
        .manifest
        .closed_at
        .as_deref()
        .map(normalize)
        .transpose()?;
    Ok(Prepared {
        archive,
        catalog,
        managed,
        expected,
    })
}

pub async fn preview(
    pool: &PgPool,
    project: Uuid,
    root: Option<&std::path::Path>,
    request: ImportRequest,
) -> Result<ImportPreview, ApiError> {
    let prepared = prepare(pool, project, root, request).await?;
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
    root: Option<&std::path::Path>,
    request: ImportRequest,
) -> Result<ImportOutcome, ApiError> {
    let prepared = prepare(pool, project, root, request).await?;
    persist(pool, prepared).await
}

/// Trusted acquisition boundary, shared with isolated storage tests.
pub async fn import_acquired(
    pool: &PgPool,
    expected: local_runs::Project,
    archive: Bundle,
    acquired: crate::remote_git::RemoteCatalog,
) -> Result<ImportOutcome, ApiError> {
    persist(
        pool,
        verify(
            expected,
            archive,
            acquired.catalog,
            acquired.managed_directory,
        )?,
    )
    .await
}

async fn persist(pool: &PgPool, prepared: Prepared) -> Result<ImportOutcome, ApiError> {
    let Prepared {
        mut archive,
        catalog,
        managed,
        expected,
    } = prepared;
    let project = expected.id;
    let source_run_id = archive.manifest.id;
    archive.manifest.id = Uuid::new_v4();
    let fingerprint = archive.fingerprint().map_err(|_| invalid())?;
    let m = &archive.manifest;
    let mut tx = pool.begin().await.map_err(storage)?;
    let (url,path,branch,revision,counter): (Option<String>,Option<String>,String,i64,String) = sqlx::query_as("SELECT repository_url,repository_path,published_branch,acceptance_revision,allocation_counter FROM projects WHERE id=$1 FOR UPDATE")
        .bind(project).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or_else(local_runs::missing)?;
    if url != expected.repository_url
        || path != expected.repository_path
        || branch != expected.published_branch
        || revision != expected.acceptance_revision
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "source_changed",
            "Source settings changed during import; inspect and retry explicitly",
        ));
    }
    let source = local_runs::store_verified_catalog(&mut tx, project, &catalog, &managed).await?;
    let floor = catalog.cases().iter().fold(counter, |floor, case| {
        crate::allocation::maximum(&floor, case.id())
    });
    sqlx::query("UPDATE projects SET allocation_counter=$1 WHERE id=$2")
        .bind(floor)
        .bind(project)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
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
