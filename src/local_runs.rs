//! Local pilot persistence. Catalogs/document versions are append-only through
//! this API; each run shares an immutable starting catalog. No editing/results.

use std::path::{Path, PathBuf};

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    AcceptedCatalog,
    git::{local_repository, read_configured_git_snapshot},
};

pub const INDEX_VERSION: i32 = 1;

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: &'static str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(serde_json::json!({"code":self.code,"message":self.message})),
        )
            .into_response()
    }
}

pub(crate) fn failure(status: StatusCode, code: &'static str, message: &'static str) -> ApiError {
    ApiError {
        status,
        code,
        message,
    }
}
pub(crate) fn storage(_: sqlx::Error) -> ApiError {
    failure(
        StatusCode::SERVICE_UNAVAILABLE,
        "storage_failed",
        "Database operation failed; no partial run is committed",
    )
}
pub(crate) fn missing() -> ApiError {
    failure(
        StatusCode::NOT_FOUND,
        "not_found",
        "Project or run not found",
    )
}
fn conflict() -> ApiError {
    failure(
        StatusCode::CONFLICT,
        "acceptance_changed",
        "Accepted state changed during this operation; retry explicitly",
    )
}
fn git_failure(_: crate::GitReadError) -> ApiError {
    failure(
        StatusCode::UNPROCESSABLE_ENTITY,
        "git_read_failed",
        "Cannot read the configured local Git repository/branch; check Git installation, repository availability, committed qar.toml, and branch name",
    )
}
fn invalid_catalog(_: crate::AcceptedCatalogError) -> ApiError {
    failure(
        StatusCode::UNPROCESSABLE_ENTITY,
        "invalid_catalog",
        "Committed catalog fails publish validation; use qar validate --revision with --mode publish for diagnostics",
    )
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub repository_key: String,
    pub repository_path: String,
    pub published_branch: String,
    pub accepted_commit: Option<String>,
    pub acceptance_revision: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterProject {
    pub repository_path: PathBuf,
    pub published_branch: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunDocument {
    pub path: String,
    pub document_version_id: i64,
    pub source: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RunCase {
    pub id: String,
    pub document_path: String,
    pub source_start: i64,
    pub source_end: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StoredRun {
    pub id: Uuid,
    pub project_id: Uuid,
    pub starting_catalog_id: Uuid,
    pub commit_id: String,
    pub managed_directory: String,
    pub index_version: i32,
    pub created_at: String,
    pub state: crate::RunState,
    pub closed_at: Option<String>,
    pub documents: Vec<RunDocument>,
    pub cases: Vec<RunCase>,
    pub results: Vec<crate::persistent_results::StoredResult>,
}

async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(job).await.map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "worker_failed",
            "Git worker failed",
        )
    })?
}

pub async fn register(pool: &PgPool, request: RegisterProject) -> Result<Project, ApiError> {
    let branch = request.published_branch.clone();
    let common =
        blocking(move || local_repository(&request.repository_path, &branch).map_err(git_failure))
            .await?;
    let path = common
        .to_str()
        .ok_or_else(|| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_path",
                "Local repository path must be UTF-8",
            )
        })?
        .to_owned();
    let key = if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.clone()
    };
    sqlx::query("INSERT INTO projects (id, repository_key, repository_path, published_branch) VALUES ($1,$2,$3,$4) ON CONFLICT (repository_key) DO NOTHING")
        .bind(Uuid::new_v4()).bind(&key).bind(&path).bind(&request.published_branch).execute(pool).await.map_err(storage)?;
    let id: Uuid = sqlx::query_scalar("SELECT id FROM projects WHERE repository_key = $1")
        .bind(&key)
        .fetch_one(pool)
        .await
        .map_err(storage)?;
    let project = project(pool, id).await?;
    if project.published_branch != request.published_branch {
        return Err(failure(
            StatusCode::CONFLICT,
            "settings_conflict",
            "Repository is already registered with a different published branch",
        ));
    }
    Ok(project)
}

pub async fn project(pool: &PgPool, id: Uuid) -> Result<Project, ApiError> {
    let row: Option<(Uuid,String,String,String,Option<String>,i64)> = sqlx::query_as("SELECT id, repository_key, repository_path, published_branch, accepted_commit, acceptance_revision FROM projects WHERE id=$1")
        .bind(id).fetch_optional(pool).await.map_err(storage)?;
    let (
        id,
        repository_key,
        repository_path,
        published_branch,
        accepted_commit,
        acceptance_revision,
    ) = row.ok_or_else(missing)?;
    Ok(Project {
        id,
        repository_key,
        repository_path,
        published_branch,
        accepted_commit,
        acceptance_revision,
    })
}

fn load(path: &Path, revision: &str) -> Result<(AcceptedCatalog, String), ApiError> {
    let (source, managed) =
        read_configured_git_snapshot(path, None, revision).map_err(git_failure)?;
    let catalog = AcceptedCatalog::from_published(source).map_err(invalid_catalog)?;
    let managed = managed
        .to_str()
        .ok_or_else(|| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_path",
                "Managed path must be UTF-8",
            )
        })?
        .to_owned();
    let managed = if cfg!(windows) {
        managed.replace('\\', "/")
    } else {
        managed
    };
    Ok((catalog, managed))
}

pub async fn accept(pool: &PgPool, id: Uuid) -> Result<Project, ApiError> {
    let current = project(pool, id).await?;
    let path = PathBuf::from(&current.repository_path);
    let branch = format!("refs/heads/{}", current.published_branch);
    let (catalog, _) = blocking(move || load(&path, &branch)).await?;
    let changed = sqlx::query("UPDATE projects SET accepted_commit=$1, acceptance_revision=acceptance_revision+1 WHERE id=$2 AND acceptance_revision=$3 AND acceptance_revision < 9223372036854775807")
        .bind(catalog.commit_id()).bind(id).bind(current.acceptance_revision).execute(pool).await.map_err(storage)?;
    if changed.rows_affected() != 1 {
        return Err(conflict());
    }
    project(pool, id).await
}

async fn catalog_id(pool: &PgPool, project: Uuid, commit: &str) -> Result<Option<Uuid>, ApiError> {
    sqlx::query_scalar(
        "SELECT id FROM catalogs WHERE project_id=$1 AND commit_id=$2 AND index_version=$3",
    )
    .bind(project)
    .bind(commit)
    .bind(INDEX_VERSION)
    .fetch_optional(pool)
    .await
    .map_err(storage)
}

pub async fn create_run(pool: &PgPool, id: Uuid) -> Result<StoredRun, ApiError> {
    let current = project(pool, id).await?;
    let commit = current.accepted_commit.clone().ok_or_else(|| {
        failure(
            StatusCode::CONFLICT,
            "no_accepted_catalog",
            "Accept a valid published commit before creating a run",
        )
    })?;
    let existing = catalog_id(pool, id, &commit).await?;
    // No Git access is needed if this exact accepted catalog is already stored.
    let loaded = if existing.is_none() {
        let path = PathBuf::from(&current.repository_path);
        let revision = commit.clone();
        Some(blocking(move || load(&path, &revision)).await?)
    } else {
        None
    };
    let mut tx = pool.begin().await.map_err(storage)?;
    // Per-project lock serializes first materialization and keeps acceptance
    // stable until the complete run is committed. Git reads happen before it.
    let revision: i64 =
        sqlx::query_scalar("SELECT acceptance_revision FROM projects WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(storage)?;
    if revision != current.acceptance_revision {
        return Err(conflict());
    }
    let catalog: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM catalogs WHERE project_id=$1 AND commit_id=$2 AND index_version=$3",
    )
    .bind(id)
    .bind(&commit)
    .bind(INDEX_VERSION)
    .fetch_optional(&mut *tx)
    .await
    .map_err(storage)?;
    let catalog = match catalog {
        Some(catalog) => catalog,
        None => {
            let (source, managed) = loaded.ok_or_else(conflict)?;
            insert_catalog(&mut tx, id, &source, &managed).await?
        }
    };
    let run = Uuid::new_v4();
    sqlx::query("INSERT INTO runs (id, project_id, starting_catalog_id) VALUES ($1,$2,$3)")
        .bind(run)
        .bind(id)
        .bind(catalog)
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    read_run(pool, id, run).await
}

async fn insert_catalog(
    tx: &mut Transaction<'_, Postgres>,
    project: Uuid,
    source: &AcceptedCatalog,
    managed: &str,
) -> Result<Uuid, ApiError> {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO catalogs (id,project_id,commit_id,managed_directory,index_version) VALUES ($1,$2,$3,$4,$5)")
        .bind(id).bind(project).bind(source.commit_id()).bind(managed).bind(INDEX_VERSION).execute(&mut **tx).await.map_err(storage)?;
    let mut paths = Vec::new();
    for document in source.documents() {
        let path = document
            .path
            .to_str()
            .ok_or_else(|| {
                failure(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "invalid_path",
                    "Document path must be UTF-8",
                )
            })?
            .to_owned();
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path
        };
        let bytes = document.source.as_bytes();
        let hash = Sha256::digest(bytes).to_vec();
        // Serialized by the project lock. Also compare bytes rather than trust
        // a digest collision as proof of identical contents.
        sqlx::query("INSERT INTO document_versions (project_id,content_hash,source_bytes) VALUES ($1,$2,$3) ON CONFLICT (project_id,content_hash) DO NOTHING")
            .bind(project).bind(&hash).bind(bytes).execute(&mut **tx).await.map_err(storage)?;
        let (version,stored): (i64,Vec<u8>) = sqlx::query_as("SELECT id, source_bytes FROM document_versions WHERE project_id=$1 AND content_hash=$2")
            .bind(project).bind(&hash).fetch_one(&mut **tx).await.map_err(storage)?;
        if stored != bytes {
            return Err(failure(
                StatusCode::CONFLICT,
                "hash_collision",
                "Document hash matched different bytes; snapshot was not saved",
            ));
        }
        sqlx::query("INSERT INTO catalog_documents (project_id,catalog_id,path,document_version_id) VALUES ($1,$2,$3,$4)")
            .bind(project).bind(id).bind(&path).bind(version).execute(&mut **tx).await.map_err(storage)?;
        paths.push(path);
    }
    for case in source.cases() {
        let range = case.source_range();
        let start = i64::try_from(range.start).map_err(|_| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "source_too_large",
                "Source range exceeds storage limits",
            )
        })?;
        let end = i64::try_from(range.end).map_err(|_| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "source_too_large",
                "Source range exceeds storage limits",
            )
        })?;
        sqlx::query("INSERT INTO catalog_cases (catalog_id,case_id,document_path,source_start,source_end) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(case.id()).bind(&paths[case.document_index()]).bind(start).bind(end).execute(&mut **tx).await.map_err(storage)?;
    }
    Ok(id)
}

pub async fn read_run(pool: &PgPool, project: Uuid, run: Uuid) -> Result<StoredRun, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    // One coherent read of state and results, including during concurrent writes.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    let row: Option<(Uuid,String,String,i32,String,Option<String>)> = sqlx::query_as("SELECT c.id,c.commit_id,c.managed_directory,c.index_version,to_char(r.created_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),to_char(r.closed_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') FROM runs r JOIN catalogs c ON c.id=r.starting_catalog_id WHERE r.id=$1 AND r.project_id=$2")
        .bind(run).bind(project).fetch_optional(&mut *tx).await.map_err(storage)?;
    let (catalog, commit_id, managed_directory, index_version, created_at, closed_at) =
        row.ok_or_else(missing)?;
    let rows: Vec<(String,i64,Vec<u8>)> = sqlx::query_as("SELECT d.path,v.id,v.source_bytes FROM catalog_documents d JOIN document_versions v ON v.id=d.document_version_id WHERE d.catalog_id=$1 ORDER BY d.path COLLATE \"C\"")
        .bind(catalog).fetch_all(&mut *tx).await.map_err(storage)?;
    let mut documents = Vec::new();
    for (path, document_version_id, bytes) in rows {
        let source = String::from_utf8(bytes).map_err(|_| {
            failure(
                StatusCode::INTERNAL_SERVER_ERROR,
                "corrupt_snapshot",
                "Stored document is not UTF-8",
            )
        })?;
        documents.push(RunDocument {
            path,
            document_version_id,
            source,
        });
    }
    let rows: Vec<(String,String,i64,i64)> = sqlx::query_as("SELECT case_id,document_path,source_start,source_end FROM catalog_cases WHERE catalog_id=$1 ORDER BY document_path COLLATE \"C\",source_start")
        .bind(catalog).fetch_all(&mut *tx).await.map_err(storage)?;
    let cases = rows
        .into_iter()
        .map(|(id, document_path, source_start, source_end)| RunCase {
            id,
            document_path,
            source_start,
            source_end,
        })
        .collect();
    let results = crate::persistent_results::read_results(&mut tx, run).await?;
    tx.commit().await.map_err(storage)?;
    let state = if closed_at.is_some() {
        crate::RunState::Closed
    } else {
        crate::RunState::Open
    };
    Ok(StoredRun {
        id: run,
        project_id: project,
        starting_catalog_id: catalog,
        commit_id,
        managed_directory,
        index_version,
        created_at,
        state,
        closed_at,
        documents,
        cases,
        results,
    })
}
