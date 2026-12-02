//! Exact remote registration; associations preserve project history and ID seeds.
use super::catalogs::{self, ApiError, Project, failure, missing, storage};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRemoteProject {
    pub repository_url: String,
    pub published_branch: String,
    #[serde(default)]
    pub project_id: Option<Uuid>,
}

pub fn pending() -> ApiError {
    failure(
        StatusCode::CONFLICT,
        "remote_source_pending",
        "Remote projects require URL-based allocation and fetch-on-creation; local-path operations are unavailable. Existing saved runs remain usable",
    )
}

pub fn local_path(project: &Project) -> Result<&str, ApiError> {
    if project.repository_url.is_some() {
        return Err(pending());
    }
    project.repository_path.as_deref().ok_or_else(pending)
}

/// UUID-derived location, independent of URL spelling and local checkout paths.
pub fn cache_path(root: &Path, project: Uuid) -> Result<PathBuf, ApiError> {
    if !root.is_absolute() {
        return Err(failure(
            StatusCode::BAD_REQUEST,
            "invalid_cache_root",
            "QAR_GIT_CACHE_DIR must be an absolute service-owned directory",
        ));
    }
    Ok(root.join(project.to_string()))
}

fn settings_match(project: &Project, request: &RegisterRemoteProject) -> Result<(), ApiError> {
    if project.repository_url.as_deref() != Some(&request.repository_url)
        || project.published_branch != request.published_branch
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "settings_conflict",
            "Project already has different remote settings; no URL aliases, source replacement or implicit branch updates are supported",
        ));
    }
    Ok(())
}

pub async fn register(
    pool: &PgPool,
    cache_root: Option<&Path>,
    request: RegisterRemoteProject,
) -> Result<Project, ApiError> {
    crate::remote_git::RemoteSource::new(&request.repository_url, &request.published_branch)
        .map_err(|_| {
            failure(
                StatusCode::BAD_REQUEST,
                "invalid_remote_settings",
                "Expected a credential-free HTTPS/OpenSSH URL and relative branch name",
            )
        })?;
    let root = cache_root.ok_or_else(|| {
        failure(
            StatusCode::CONFLICT,
            "cache_not_configured",
            "Set an absolute QAR_GIT_CACHE_DIR on the service before registering remote projects",
        )
    })?;
    cache_path(root, Uuid::nil())?;
    let Some(id) = request.project_id else {
        sqlx::query("INSERT INTO projects (id,repository_url,published_branch) VALUES ($1,$2,$3) ON CONFLICT (repository_url) DO NOTHING")
            .bind(Uuid::new_v4()).bind(&request.repository_url).bind(&request.published_branch).execute(pool).await.map_err(storage)?;
        let id: Uuid = sqlx::query_scalar("SELECT id FROM projects WHERE repository_url=$1")
            .bind(&request.repository_url)
            .fetch_one(pool)
            .await
            .map_err(storage)?;
        let project = catalogs::project(pool, id).await?;
        settings_match(&project, &request)?;
        return Ok(project);
    };
    let before = catalogs::project(pool, id).await?;
    if before.repository_url.is_some() {
        settings_match(&before, &request)?;
        return Ok(before);
    }
    // A never-materialized accepted catalog can contain IDs absent from the DB.
    let cached: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM catalogs WHERE project_id=$1 AND commit_id=$2 AND index_version=$3)")
        .bind(id).bind(&before.allocation_seed_commit).bind(catalogs::INDEX_VERSION).fetch_one(pool).await.map_err(storage)?;
    let seed = if let Some(commit) = before.allocation_seed_commit.clone().filter(|_| !cached) {
        let path = local_path(&before)?.to_owned();
        tokio::task::spawn_blocking(move || {
            let (source, _) = catalogs::load(Path::new(&path), &commit)?;
            Ok::<_, ApiError>(source.cases().iter().fold("0".to_owned(), |floor, case| {
                crate::allocation::maximum(&floor, case.id())
            }))
        })
        .await
        .map_err(|_| {
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "worker_failed",
                "Cannot seed remote project's ID counter",
            )
        })??
    } else {
        "0".into()
    };
    let mut tx = pool.begin().await.map_err(storage)?;
    type Row = (Option<String>, String, Option<String>, i64, String);
    let (url, branch, accepted, revision, counter): Row = sqlx::query_as("SELECT repository_url,published_branch,allocation_seed_commit,source_revision,allocation_counter FROM projects WHERE id=$1 FOR UPDATE")
        .bind(id).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or_else(missing)?;
    if let Some(url) = url {
        if url != request.repository_url || branch != request.published_branch {
            return Err(failure(
                StatusCode::CONFLICT,
                "settings_conflict",
                "Another registration configured different remote settings",
            ));
        }
        tx.commit().await.map_err(storage)?;
        return catalogs::project(pool, id).await;
    }
    if revision != before.source_revision
        || accepted != before.allocation_seed_commit
        || revision == i64::MAX
    {
        return Err(failure(
            StatusCode::CONFLICT,
            "source_changed",
            "Legacy allocation seed changed or source revision exhausted; inspect and retry explicitly",
        ));
    }
    let known: Option<String> = sqlx::query_scalar("SELECT cc.case_id FROM catalog_cases cc JOIN catalogs c ON c.id=cc.catalog_id WHERE c.project_id=$1 ORDER BY length(cc.case_id) DESC,cc.case_id COLLATE \"C\" DESC LIMIT 1")
        .bind(id).fetch_optional(&mut *tx).await.map_err(storage)?;
    let floor = crate::allocation::maximum(
        &crate::allocation::maximum(&counter, &seed),
        known.as_deref().unwrap_or("0"),
    );
    sqlx::query("UPDATE projects SET repository_url=$1,published_branch=$2,allocation_counter=$3,allocation_seed_commit=NULL,source_revision=source_revision+1 WHERE id=$4")
        .bind(&request.repository_url).bind(&request.published_branch).bind(floor).bind(id).execute(&mut *tx).await.map_err(|error| {
            if error.as_database_error().is_some_and(|error| error.code().as_deref() == Some("23505")) {
                failure(StatusCode::CONFLICT, "remote_already_registered", "This exact URL belongs to another project; use that project instead of merging identities")
            } else { storage(error) }
        })?;
    tx.commit().await.map_err(storage)?;
    catalogs::project(pool, id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn invalid_settings_and_missing_cache_fail_before_database_access() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://127.0.0.1:1/unused")
            .unwrap();
        let request = RegisterRemoteProject {
            repository_url: "https://example.invalid/team/repo.git".into(),
            published_branch: "main".into(),
            project_id: None,
        };
        assert_eq!(
            register(&pool, None, request.clone())
                .await
                .unwrap_err()
                .code,
            "cache_not_configured"
        );
        assert_eq!(
            register(&pool, Some(Path::new("relative")), request.clone())
                .await
                .unwrap_err()
                .code,
            "invalid_cache_root"
        );
        let mut secret = request;
        secret.repository_url = "https://private-token@example.invalid/repo".into();
        let error = register(&pool, None, secret).await.unwrap_err();
        assert_eq!(error.code, "invalid_remote_settings");
        assert!(!format!("{error:?}").contains("private-token"));
    }

    #[test]
    fn cache_locations_are_uuid_derived_and_configuration_requires_absolute_paths() {
        let root = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        assert_eq!(
            cache_path(root.path(), id).unwrap(),
            root.path().join(id.to_string())
        );
        assert!(
            crate::service::ServiceConfig::from_values(Some("postgres://localhost/test"), None)
                .unwrap()
                .with_git_cache_dir("relative".into())
                .is_err()
        );
        assert!(
            crate::service::ServiceConfig::from_values(Some("postgres://localhost/test"), None)
                .unwrap()
                .with_git_cache_dir(root.path().join("cache"))
                .is_ok()
        );
    }
}
