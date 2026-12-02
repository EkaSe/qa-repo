//! Git acquisition is outside transactions; only immutable materialization holds the project lock.
use super::catalogs::{self, ApiError, Project, StoredRun, failure, storage};
use crate::remote_git::{Limits, RemoteCatalog, RemoteSource};
use axum::http::StatusCode;
use serde::Deserialize;
use sqlx::PgPool;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateRun {
    pub revision: Option<String>,
}

pub async fn create(
    pool: &PgPool,
    project: Project,
    root: Option<&Path>,
    request: CreateRun,
) -> Result<StoredRun, ApiError> {
    let acquired = acquire(&project, root, request.revision).await?;
    materialize(pool, &project, acquired).await
}

/// Trusted acquired catalog boundary, also usable by isolated storage tests.
pub async fn materialize(
    pool: &PgPool,
    expected: &Project,
    acquired: RemoteCatalog,
) -> Result<StoredRun, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    let (url, path, branch, revision, counter): (Option<String>,Option<String>,String,i64,String) = sqlx::query_as("SELECT repository_url,repository_path,published_branch,source_revision,allocation_counter FROM projects WHERE id=$1 FOR UPDATE")
        .bind(expected.id).fetch_one(&mut *tx).await.map_err(storage)?;
    if url != expected.repository_url
        || path != expected.repository_path
        || branch != expected.published_branch
        || revision != expected.source_revision
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "source_changed",
            "Source settings changed during acquisition; inspect and retry explicitly",
        ));
    }
    let catalog = catalogs::store_verified_catalog(
        &mut tx,
        expected.id,
        &acquired.catalog,
        &acquired.managed_directory,
    )
    .await?;
    let floor = acquired
        .catalog
        .cases()
        .iter()
        .fold(counter, |floor, case| {
            crate::allocation::maximum(&floor, case.id())
        });
    sqlx::query("UPDATE projects SET allocation_counter=$1 WHERE id=$2")
        .bind(floor)
        .bind(expected.id)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    let run = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO runs (id,project_id,starting_catalog_id,source_branch) VALUES ($1,$2,$3,$4)",
    )
    .bind(run)
    .bind(expected.id)
    .bind(catalog)
    .bind(acquired.source_branch)
    .execute(&mut *tx)
    .await
    .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    catalogs::read_run(pool, expected.id, run).await
}

pub(crate) async fn acquire(
    project: &Project,
    root: Option<&Path>,
    revision: Option<String>,
) -> Result<RemoteCatalog, ApiError> {
    let root = root.ok_or_else(|| {
        failure(
            StatusCode::CONFLICT,
            "cache_not_configured",
            "Set QAR_GIT_CACHE_DIR before creating remote runs",
        )
    })?;
    let cache = super::project_sources::cache_path(root, project.id)?;
    let source = RemoteSource::new(
        project
            .repository_url
            .as_deref()
            .ok_or_else(super::project_sources::pending)?,
        &project.published_branch,
    )
    .map_err(|_| {
        failure(
            StatusCode::BAD_REQUEST,
            "invalid_remote_settings",
            "Project has invalid remote settings",
        )
    })?;
    tokio::task::spawn_blocking(move || {
        source.acquire(&cache, revision.as_deref(), &Limits::default())
    })
    .await
    .map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "worker_failed",
            "Git acquisition worker failed",
        )
    })?
    .map_err(|error| ApiError {
        status: if error.code == "cache_busy" {
            StatusCode::CONFLICT
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        },
        code: error.code,
        message: error.message,
    })
}
