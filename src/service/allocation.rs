//! Project-row serialized counter advancement; numbers are committed before reply.
use super::catalogs::{ApiError, failure, missing};
use crate::{
    ValidationMode,
    allocation::{self, Allocation},
};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocateIds {
    pub repository_path: PathBuf,
    pub minimum_exclusive: String,
    pub count: u32,
}

fn storage(_: sqlx::Error) -> ApiError {
    failure(
        StatusCode::SERVICE_UNAVAILABLE,
        "allocation_storage_failed",
        "Counter operation failed; numbers may have been consumed. Retry explicitly; gaps are allowed",
    )
}

pub async fn allocate(
    pool: &PgPool,
    project: Uuid,
    request: AllocateIds,
) -> Result<Allocation, ApiError> {
    if !allocation::valid_counter(&request.minimum_exclusive)
        || !(1..=allocation::MAX_ALLOCATION).contains(&request.count)
    {
        return Err(failure(
            StatusCode::BAD_REQUEST,
            "invalid_allocation",
            "Expected a canonical decimal floor and count 1..=100000",
        ));
    }
    let mut tx = pool.begin().await.map_err(storage)?;
    let (key, path, accepted, persisted, remote): (Option<String>, Option<String>, Option<String>, String, Option<String>) = sqlx::query_as(
        "SELECT repository_key,repository_path,accepted_commit,allocation_counter,repository_url FROM projects WHERE id=$1 FOR UPDATE")
        .bind(project).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or_else(missing)?;
    if remote.is_some() {
        return Err(super::project_sources::pending());
    }
    let key = key.ok_or_else(super::project_sources::pending)?;
    let path = path.ok_or_else(super::project_sources::pending)?;
    let floor = tokio::task::spawn_blocking(move || {
        let common =
            crate::git::local_repository(&request.repository_path, "qar-allocation-discovery")
                .map_err(|_| {
                    failure(
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "git_read_failed",
                        "Cannot identify the requesting local Git repository",
                    )
                })?;
        let common = common.to_str().ok_or_else(|| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_path",
                "Git path must be UTF-8",
            )
        })?;
        let actual = if cfg!(windows) {
            common.to_lowercase()
        } else {
            common.to_owned()
        };
        if actual != key {
            return Err(failure(
                StatusCode::CONFLICT,
                "repository_mismatch",
                "Project belongs to a different local repository",
            ));
        }
        let mut floor = allocation::maximum(&persisted, &request.minimum_exclusive);
        if let Some(commit) = accepted {
            let mut source =
                crate::read_configured_git_catalog(std::path::Path::new(&path), None, &commit)
                    .map_err(|_| {
                        failure(
                            StatusCode::UNPROCESSABLE_ENTITY,
                            "git_read_failed",
                            "Cannot read the accepted catalog for counter seeding",
                        )
                    })?;
            source.catalog.validate(ValidationMode::Publish);
            if !source.catalog.diagnostics.is_empty() {
                return Err(failure(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid_accepted_catalog",
                    "Accepted catalog fails publish validation",
                ));
            }
            floor = allocation::maximum(&floor, &allocation::catalog_floor(&source.catalog));
        }
        Ok(floor)
    })
    .await
    .map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "worker_failed",
            "Allocation Git worker failed",
        )
    })??;
    let allocation = Allocation::above(&floor, request.count).map_err(|_| {
        failure(
            StatusCode::BAD_REQUEST,
            "invalid_allocation",
            "Invalid allocation request",
        )
    })?;
    sqlx::query("UPDATE projects SET allocation_counter=$1 WHERE id=$2")
        .bind(&allocation.last)
        .bind(project)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    Ok(allocation)
}
