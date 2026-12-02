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
    let acquired = tokio::task::spawn_blocking(move || {
        source.acquire(&cache, request.revision.as_deref(), &Limits::default())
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
    })?;
    materialize(pool, &project, acquired).await
}

/// Trusted acquired catalog boundary, also usable by isolated storage tests.
pub async fn materialize(
    pool: &PgPool,
    expected: &Project,
    acquired: RemoteCatalog,
) -> Result<StoredRun, ApiError> {
    let bundle =
        crate::portable::Bundle::from_accepted(&acquired.catalog, &acquired.managed_directory)
            .map_err(|_| {
                failure(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid_catalog",
                    "Acquired catalog is invalid",
                )
            })?;
    let mut tx = pool.begin().await.map_err(storage)?;
    let (url, branch, revision, counter): (Option<String>,String,i64,String) = sqlx::query_as("SELECT repository_url,published_branch,acceptance_revision,allocation_counter FROM projects WHERE id=$1 FOR UPDATE")
        .bind(expected.id).fetch_one(&mut *tx).await.map_err(storage)?;
    if url.is_none()
        || url != expected.repository_url
        || branch != expected.published_branch
        || revision != expected.acceptance_revision
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "source_changed",
            "Source settings changed during acquisition; inspect and retry explicitly",
        ));
    }
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM catalogs WHERE project_id=$1 AND commit_id=$2 AND index_version=$3",
    )
    .bind(expected.id)
    .bind(acquired.catalog.commit_id())
    .bind(catalogs::INDEX_VERSION)
    .fetch_optional(&mut *tx)
    .await
    .map_err(storage)?;
    let catalog = if let Some(id) = existing {
        let documents: Vec<(String, Vec<u8>)> = sqlx::query_as("SELECT d.path,v.source_bytes FROM catalog_documents d JOIN document_versions v ON v.id=d.document_version_id WHERE d.catalog_id=$1 ORDER BY d.path COLLATE \"C\"")
            .bind(id).fetch_all(&mut *tx).await.map_err(storage)?;
        let cases: Vec<(String,String,i64,i64)> = sqlx::query_as("SELECT case_id,document_path,source_start,source_end FROM catalog_cases WHERE catalog_id=$1 ORDER BY case_id COLLATE \"C\"")
            .bind(id).fetch_all(&mut *tx).await.map_err(storage)?;
        let mut wanted: Vec<_> = bundle
            .manifest
            .documents
            .iter()
            .map(|d| (d.path.clone(), bundle.sources[&d.hash].as_bytes().to_vec()))
            .collect();
        wanted.sort();
        let mut wanted_cases: Vec<_> = bundle
            .manifest
            .cases
            .iter()
            .map(|c| {
                (
                    c.id.clone(),
                    c.document_path.clone(),
                    c.source_start as i64,
                    c.source_end as i64,
                )
            })
            .collect();
        wanted_cases.sort();
        let managed: String =
            sqlx::query_scalar("SELECT managed_directory FROM catalogs WHERE id=$1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(storage)?;
        if documents != wanted || cases != wanted_cases || managed != acquired.managed_directory {
            return Err(failure(
                StatusCode::CONFLICT,
                "snapshot_mismatch",
                "Stored catalog differs from the validated Git snapshot; no run created",
            ));
        }
        id
    } else {
        catalogs::insert_catalog(
            &mut tx,
            expected.id,
            &acquired.catalog,
            &acquired.managed_directory,
        )
        .await?
    };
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
