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

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocateRemoteIds {
    pub repository_url: String,
    pub minimum_exclusive: String,
    pub count: u32,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Request {
    Local(AllocateIds),
    Remote(AllocateRemoteIds),
}

pub async fn allocate_remote(
    pool: &PgPool,
    project: Uuid,
    root: Option<&std::path::Path>,
    request: AllocateRemoteIds,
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
    let expected = super::catalogs::project(pool, project).await?;
    if expected.repository_url.as_deref() != Some(&request.repository_url) {
        return Err(failure(
            StatusCode::CONFLICT,
            "repository_mismatch",
            "Project belongs to a different remote repository",
        ));
    }
    let root = root.ok_or_else(|| {
        failure(
            StatusCode::CONFLICT,
            "cache_not_configured",
            "Set QAR_GIT_CACHE_DIR before remote allocation",
        )
    })?;
    let cache = super::project_sources::cache_path(root, project)?;
    let source =
        crate::remote_git::RemoteSource::new(&request.repository_url, &expected.published_branch)
            .map_err(|_| {
            failure(
                StatusCode::BAD_REQUEST,
                "invalid_remote_settings",
                "Project has invalid remote settings",
            )
        })?;
    let seed = tokio::task::spawn_blocking(move || {
        source.acquire_allocation_seed(&cache, &crate::remote_git::Limits::default())
    })
    .await
    .map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "worker_failed",
            "Allocation Git worker failed",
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
    reserve_remote(pool, &expected, request, seed).await
}

/// Trusted acquisition boundary; draft seeds never become accepted catalogs.
pub async fn reserve_remote(
    pool: &PgPool,
    expected: &super::catalogs::Project,
    request: AllocateRemoteIds,
    seed: crate::remote_git::AllocationSeed,
) -> Result<Allocation, ApiError> {
    if !allocation::valid_counter(&request.minimum_exclusive)
        || !allocation::valid_counter(&seed.maximum_id)
        || !(1..=allocation::MAX_ALLOCATION).contains(&request.count)
    {
        return Err(failure(
            StatusCode::BAD_REQUEST,
            "invalid_allocation",
            "Invalid allocation request",
        ));
    }
    let mut tx = pool.begin().await.map_err(storage)?;
    let (url, branch, revision, counter): (Option<String>,String,i64,String) = sqlx::query_as("SELECT repository_url,published_branch,source_revision,allocation_counter FROM projects WHERE id=$1 FOR UPDATE")
        .bind(expected.id).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or_else(missing)?;
    if url.as_deref() != Some(&request.repository_url)
        || url != expected.repository_url
        || branch != expected.published_branch
        || revision != expected.source_revision
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "source_changed",
            "Source settings changed during acquisition; inspect and retry explicitly",
        ));
    }
    let floor = allocation::maximum(
        &allocation::maximum(&counter, &request.minimum_exclusive),
        &seed.maximum_id,
    );
    let result = Allocation::above(&floor, request.count).map_err(|_| {
        failure(
            StatusCode::BAD_REQUEST,
            "invalid_allocation",
            "Invalid allocation request",
        )
    })?;
    sqlx::query("UPDATE projects SET allocation_counter=$1 WHERE id=$2")
        .bind(&result.last)
        .bind(expected.id)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    Ok(result)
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
    let (key, path, accepted, persisted, remote, branch): (Option<String>, Option<String>, Option<String>, String, Option<String>, String) = sqlx::query_as(
        "SELECT repository_key,repository_path,allocation_seed_commit,allocation_counter,repository_url,published_branch FROM projects WHERE id=$1 FOR UPDATE")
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
                            "Cannot read the legacy allocation seed; recover its Git objects before allocating",
                        )
                    })?;
            source.catalog.validate(ValidationMode::Publish);
            if !source.catalog.diagnostics.is_empty() {
                return Err(failure(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid_legacy_seed",
                    "Legacy allocation seed fails validation",
                ));
            }
            floor = allocation::maximum(&floor, &allocation::catalog_floor(&source.catalog));
        }
        let mut source = crate::read_configured_git_catalog(
            std::path::Path::new(&path), None, &format!("refs/heads/{branch}"),
        ).map_err(|_| {
            failure(StatusCode::UNPROCESSABLE_ENTITY, "git_read_failed",
                "Cannot read configured local branch for allocation; commit qar.toml and check branch availability")
        })?;
        source.catalog.validate(ValidationMode::Draft);
        if !source.catalog.diagnostics.is_empty() {
            return Err(failure(StatusCode::UNPROCESSABLE_ENTITY, "invalid_catalog",
                "Configured branch fails draft validation; fix malformed/duplicate IDs"));
        }
        floor = allocation::maximum(&floor, &allocation::catalog_floor(&source.catalog));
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
    sqlx::query(
        "UPDATE projects SET allocation_counter=$1,allocation_seed_commit=NULL WHERE id=$2",
    )
    .bind(&allocation.last)
    .bind(project)
    .execute(&mut *tx)
    .await
    .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    Ok(allocation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_wire_forms_are_exclusive_and_strict() {
        let remote = serde_json::json!({"repository_url":"https://example.invalid/repo.git","minimum_exclusive":"0","count":1});
        assert!(matches!(
            serde_json::from_value::<Request>(remote.clone()).unwrap(),
            Request::Remote(_)
        ));
        let mut mixed = remote;
        mixed["repository_path"] = serde_json::json!("/checkout");
        assert!(serde_json::from_value::<Request>(mixed).is_err());
        assert!(
            serde_json::from_value::<Request>(
                serde_json::json!({"minimum_exclusive":"0","count":1})
            )
            .is_err()
        );
    }
}
