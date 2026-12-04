//! Localhost HTTP/PostgreSQL service and local pilot project/run endpoints.

pub mod allocation;
pub mod auth;
pub mod catalogs;
pub mod imports;
pub mod project_sources;
pub mod remote_runs;
pub mod results;

use std::{
    env, fmt,
    future::{Future, IntoFuture},
    net::SocketAddr,
    str::FromStr,
    time::Duration,
};

use self::catalogs::{self as local_runs, ApiError, Project, RegisterProject, StoredRun};
use self::results::{self as persistent_results, OverwriteResult, RecordResult, StoredResult};
use axum::{
    Extension, Json, Router,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, QueryRejection},
    },
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use serde_json::{Value, json};
use sqlx::{
    ConnectOptions, PgPool, SqlSafeStr,
    migrate::{Migration, MigrationType, Migrator},
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tokio::{net::TcpListener, sync::oneshot, time::timeout};
use uuid::Uuid;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const READY_TIMEOUT: Duration = Duration::from_secs(2);
const MIGRATE_TIMEOUT: Duration = Duration::from_secs(15);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Parsed connection settings; Debug deliberately omits all database details.
pub struct ServiceConfig {
    connection: PgConnectOptions,
    listen: SocketAddr,
    git_cache_dir: Option<std::path::PathBuf>,
    auth_mode: auth::AuthMode,
}

impl fmt::Debug for ServiceConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceConfig")
            .field("listen", &self.listen)
            .field("database", &"<redacted>")
            .finish()
    }
}

impl ServiceConfig {
    pub fn from_env() -> Result<Self, ServiceError> {
        let database = env::var("DATABASE_URL").map_err(|_| ServiceError::MissingDatabaseUrl)?;
        let listen = match env::var("QAR_LISTEN_ADDR") {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            Err(_) => return Err(ServiceError::InvalidListenAddress),
        };
        let mut config = Self::from_values(Some(&database), listen.as_deref())?;
        config.auth_mode = match env::var("QAR_AUTH_MODE").as_deref() {
            Ok("local") | Err(env::VarError::NotPresent) => auth::AuthMode::Local,
            Ok("token") => auth::AuthMode::Token,
            _ => return Err(ServiceError::InvalidAuthMode),
        };
        match env::var_os("QAR_GIT_CACHE_DIR") {
            Some(path) => config.with_git_cache_dir(path.into()),
            None => Ok(config),
        }
    }

    /// Useful for callers/tests without mutating process-global environment.
    pub fn from_values(database: Option<&str>, listen: Option<&str>) -> Result<Self, ServiceError> {
        let listen: SocketAddr = listen
            .unwrap_or("127.0.0.1:8080")
            .parse()
            .map_err(|_| ServiceError::InvalidListenAddress)?;
        if !listen.ip().is_loopback() {
            return Err(ServiceError::NonLoopbackAddress);
        }
        let database = database
            .filter(|value| !value.trim().is_empty())
            .ok_or(ServiceError::MissingDatabaseUrl)?;
        if !database.starts_with("postgres://") && !database.starts_with("postgresql://") {
            return Err(ServiceError::InvalidDatabaseUrl);
        }
        let connection = PgConnectOptions::from_str(database)
            .map_err(|_| ServiceError::InvalidDatabaseUrl)?
            .application_name("qar")
            .disable_statement_logging();
        Ok(Self {
            connection,
            listen,
            git_cache_dir: None,
            auth_mode: auth::AuthMode::Local,
        })
    }

    pub fn with_git_cache_dir(mut self, path: std::path::PathBuf) -> Result<Self, ServiceError> {
        if !path.is_absolute() {
            return Err(ServiceError::InvalidCacheDirectory);
        }
        self.git_cache_dir = Some(path);
        Ok(self)
    }

    pub fn with_token_auth(mut self) -> Self {
        self.auth_mode = auth::AuthMode::Token;
        self
    }

    pub fn listen_address(&self) -> SocketAddr {
        self.listen
    }
}

/// Errors are stage-specific but never include URLs, credentials, or raw DB errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceError {
    MissingDatabaseUrl,
    InvalidDatabaseUrl,
    InvalidListenAddress,
    NonLoopbackAddress,
    InvalidCacheDirectory,
    InvalidAuthMode,
    RuntimeFailed,
    BindFailed,
    DatabaseUnavailable,
    MigrationFailed,
    ServeFailed,
    SignalFailed,
    ShutdownTimedOut,
}

impl ServiceError {
    pub fn code(self) -> &'static str {
        match self {
            Self::MissingDatabaseUrl => "missing_database_url",
            Self::InvalidDatabaseUrl => "invalid_database_url",
            Self::InvalidListenAddress => "invalid_listen_address",
            Self::NonLoopbackAddress => "non_loopback_address",
            Self::InvalidCacheDirectory => "invalid_cache_directory",
            Self::InvalidAuthMode => "invalid_auth_mode",
            Self::RuntimeFailed => "runtime_failed",
            Self::BindFailed => "bind_failed",
            Self::DatabaseUnavailable => "database_unavailable",
            Self::MigrationFailed => "migration_failed",
            Self::ServeFailed => "serve_failed",
            Self::SignalFailed => "signal_failed",
            Self::ShutdownTimedOut => "shutdown_timed_out",
        }
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MissingDatabaseUrl => "Set DATABASE_URL to an existing PostgreSQL database",
            Self::InvalidDatabaseUrl => "DATABASE_URL must be a valid PostgreSQL connection URL",
            Self::InvalidListenAddress => "QAR_LISTEN_ADDR must be a numeric loopback IP:port",
            Self::NonLoopbackAddress => "This service supports loopback addresses only",
            Self::InvalidCacheDirectory => "QAR_GIT_CACHE_DIR must be an absolute service-owned cache directory",
            Self::InvalidAuthMode => "QAR_AUTH_MODE must be local or token",
            Self::RuntimeFailed => "Cannot start the asynchronous runtime",
            Self::BindFailed => "Cannot bind the configured localhost address; check whether its port is already in use",
            Self::DatabaseUnavailable => "Cannot connect to PostgreSQL within 5 seconds; check the service, database, credentials, and connection settings",
            Self::MigrationFailed => "Cannot apply or verify database migrations; check database permissions and migration state",
            Self::ServeFailed => "The HTTP service failed",
            Self::SignalFailed => "Cannot listen for a shutdown signal",
            Self::ShutdownTimedOut => "Graceful shutdown exceeded its deadline",
        })
    }
}
impl std::error::Error for ServiceError {}

/// Embedded SQL means installed binaries need neither a source checkout nor a
/// database at compile time. Add reviewed migrations here as the schema evolves.
pub fn migrator() -> Migrator {
    Migrator::with_migrations(vec![
        Migration::new(
            1,
            "service foundation".into(),
            MigrationType::Simple,
            include_str!("../migrations/0001_service_foundation.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            2,
            "local runs".into(),
            MigrationType::Simple,
            include_str!("../migrations/0002_local_runs.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            3,
            "run results".into(),
            MigrationType::Simple,
            include_str!("../migrations/0003_run_results.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            4,
            "run listing".into(),
            MigrationType::Simple,
            include_str!("../migrations/0004_run_listing.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            5,
            "run import".into(),
            MigrationType::Simple,
            include_str!("../migrations/0005_run_import.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            6,
            "not run status".into(),
            MigrationType::Simple,
            include_str!("../migrations/0006_not_run_status.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            7,
            "result attribution".into(),
            MigrationType::Simple,
            include_str!("../migrations/0007_result_attribution.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            8,
            "run names".into(),
            MigrationType::Simple,
            include_str!("../migrations/0008_run_names.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            9,
            "allocation counter".into(),
            MigrationType::Simple,
            include_str!("../migrations/0009_allocation_counter.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            10,
            "run source branch".into(),
            MigrationType::Simple,
            include_str!("../migrations/0010_run_source_branch.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            11,
            "remote project settings".into(),
            MigrationType::Simple,
            include_str!("../migrations/0011_remote_project_settings.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            12,
            "creation source cleanup".into(),
            MigrationType::Simple,
            include_str!("../migrations/0012_creation_source_cleanup.sql").into_sql_str(),
            false,
        ),
        Migration::new(
            13,
            "service actors".into(),
            MigrationType::Simple,
            include_str!("../migrations/0013_service_actors.sql").into_sql_str(),
            false,
        ),
    ])
}

async fn connect_and_migrate(config: &ServiceConfig) -> Result<PgPool, ServiceError> {
    let pool = timeout(
        CONNECT_TIMEOUT,
        PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(READY_TIMEOUT)
            .connect_with(config.connection.clone()),
    )
    .await
    .map_err(|_| ServiceError::DatabaseUnavailable)?
    .map_err(|_| ServiceError::DatabaseUnavailable)?;
    let result = timeout(MIGRATE_TIMEOUT, migrator().run(&pool)).await;
    if !matches!(result, Ok(Ok(()))) {
        let _ = timeout(CONNECT_TIMEOUT, pool.close()).await;
        return Err(ServiceError::MigrationFailed);
    }
    Ok(pool)
}

fn router(pool: PgPool) -> Router {
    Router::new()
        .route(
            "/health/live",
            get(|| async { Json(json!({"status":"alive"})) }),
        )
        .route("/health/ready", get(readiness))
        .merge(
            Router::new()
                .route("/api/projects", post(register_project))
                .route("/api/projects/remote", post(register_remote_project))
                .route("/api/projects/{project}", get(get_project))
                .route("/api/projects/{project}/ids/allocate", post(allocate_ids))
                .route(
                    "/api/projects/{project}/runs",
                    post(create_run).get(list_runs),
                )
                .route("/api/projects/{project}/runs/{run}", get(get_run))
                .route(
                    "/api/projects/{project}/runs/import/preview",
                    post(preview_import),
                )
                .route("/api/projects/{project}/runs/import", post(import_run))
                .route(
                    "/api/projects/{project}/runs/{run}/archive",
                    get(export_run),
                )
                .route(
                    "/api/projects/{project}/runs/{run}/results/{case}",
                    post(record_result).put(overwrite_result),
                )
                .route("/api/projects/{project}/runs/{run}/close", post(close_run))
                .route_layer(middleware::from_fn_with_state(pool.clone(), auth::guard)),
        )
        .with_state(pool)
}

fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, ApiError> {
    body.map(|Json(value)| value).map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_json",
        message: "Expected a valid JSON request with the documented fields".into(),
    })
}

fn identifier(value: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(value).map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_id",
        message: "Expected a project/run UUID".into(),
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

async fn register_project(
    State(pool): State<PgPool>,
    request: Result<Json<RegisterProject>, JsonRejection>,
) -> Result<Json<Project>, ApiError> {
    Ok(Json(local_runs::register(&pool, body(request)?).await?))
}
#[derive(Clone)]
struct GitCacheRoot(Option<std::path::PathBuf>);
async fn register_remote_project(
    State(pool): State<PgPool>,
    root: Option<Extension<GitCacheRoot>>,
    request: Result<Json<project_sources::RegisterRemoteProject>, JsonRejection>,
) -> Result<Json<Project>, ApiError> {
    let root = root.as_ref().and_then(|Extension(root)| root.0.as_deref());
    Ok(Json(
        project_sources::register(&pool, root, body(request)?).await?,
    ))
}
async fn get_project(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let project = local_runs::project(&pool, identifier(&project)?).await?;
    Ok(Json(json!({"project":project})))
}
async fn allocate_ids(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
    root: Option<Extension<GitCacheRoot>>,
    request: Result<Json<allocation::Request>, JsonRejection>,
) -> Result<Json<crate::allocation::Allocation>, ApiError> {
    let id = identifier(&project)?;
    Ok(Json(match body(request)? {
        allocation::Request::Local(request) => allocation::allocate(&pool, id, request).await?,
        allocation::Request::Remote(request) => {
            allocation::allocate_remote(
                &pool,
                id,
                root.as_ref().and_then(|r| r.0.0.as_deref()),
                request,
            )
            .await?
        }
    }))
}
async fn create_run(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
    root: Option<Extension<GitCacheRoot>>,
    request: Result<Json<remote_runs::CreateRun>, JsonRejection>,
) -> Result<(StatusCode, Json<StoredRun>), ApiError> {
    let request = body(request)?;
    let id = identifier(&project)?;
    let project = local_runs::project(&pool, id).await?;
    let saved = if project.repository_url.is_some() {
        remote_runs::create(
            &pool,
            project,
            root.as_ref().and_then(|Extension(root)| root.0.as_deref()),
            request,
        )
        .await?
    } else {
        local_runs::create_run_from_revision(&pool, id, request.revision).await?
    };
    Ok((StatusCode::CREATED, Json(saved)))
}
async fn get_run(
    State(pool): State<PgPool>,
    Path((project, run)): Path<(String, String)>,
) -> Result<Json<StoredRun>, ApiError> {
    Ok(Json(
        local_runs::read_run(&pool, identifier(&project)?, identifier(&run)?).await?,
    ))
}

async fn export_run(
    State(pool): State<PgPool>,
    Path((project, run)): Path<(String, String)>,
) -> Result<Json<crate::portable::Bundle>, ApiError> {
    let saved = local_runs::read_run(&pool, identifier(&project)?, identifier(&run)?).await?;
    let bundle = tokio::task::spawn_blocking(move || crate::portable::Bundle::try_from(&saved))
        .await
        .map_err(|_| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "worker_failed",
            message: "Archive conversion worker failed".into(),
        })?
        .map_err(|_| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "invalid_snapshot",
            message: "Stored run cannot be converted to a validated portable archive".into(),
        })?;
    Ok(Json(bundle))
}

async fn preview_import(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
    root: Option<Extension<GitCacheRoot>>,
    request: Result<Json<imports::ImportRequest>, JsonRejection>,
) -> Result<Json<imports::ImportPreview>, ApiError> {
    Ok(Json(
        imports::preview(
            &pool,
            identifier(&project)?,
            root.as_ref().and_then(|r| r.0.0.as_deref()),
            body(request)?,
        )
        .await?,
    ))
}

async fn import_run(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
    root: Option<Extension<GitCacheRoot>>,
    actor: Option<Extension<auth::Actor>>,
    request: Result<Json<imports::ImportRequest>, JsonRejection>,
) -> Result<Json<imports::ImportOutcome>, ApiError> {
    Ok(Json(
        imports::import_attributed(
            &pool,
            identifier(&project)?,
            root.as_ref().and_then(|r| r.0.0.as_deref()),
            body(request)?,
            actor.as_ref().map(|a| a.0.attribution()).transpose()?,
        )
        .await?,
    ))
}

async fn list_runs(
    State(pool): State<PgPool>,
    Path(project): Path<String>,
    query: Result<Query<local_runs::RunListOptions>, QueryRejection>,
) -> Result<Json<local_runs::RunPage>, ApiError> {
    let Query(options) = query.map_err(|_| ApiError {
        status: StatusCode::BAD_REQUEST,
        code: "invalid_pagination",
        message: "Expected limit=1..100 and an optional before run UUID".into(),
    })?;
    Ok(Json(
        local_runs::list_runs(&pool, identifier(&project)?, options).await?,
    ))
}

async fn readiness(State(pool): State<PgPool>) -> (StatusCode, Json<Value>) {
    match timeout(
        READY_TIMEOUT,
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&pool),
    )
    .await
    {
        Ok(Ok(1)) => (StatusCode::OK, Json(json!({"status":"ready"}))),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"status":"not_ready", "code":"database_unavailable"})),
        ),
    }
}

#[derive(Clone)]
pub(crate) struct IdentityFile(pub Option<std::path::PathBuf>);

pub(crate) fn local_attribution(
    path: Option<&std::path::Path>,
) -> Result<Option<crate::local_identity::Attribution>, ApiError> {
    crate::local_identity::for_write_from(path)
        .map(Some)
        .map_err(persistent_results::identity_error)
}

fn request_attribution(
    actor: Option<&auth::Actor>,
    path: Option<&std::path::Path>,
) -> Result<Option<crate::local_identity::Attribution>, ApiError> {
    match actor {
        Some(actor) => actor.attribution().map(Some),
        None => local_attribution(path),
    }
}

async fn record_result(
    State(pool): State<PgPool>,
    identity: Option<Extension<IdentityFile>>,
    actor: Option<Extension<auth::Actor>>,
    Path((project, run, case)): Path<(String, String, String)>,
    request: Result<Json<RecordResult>, JsonRejection>,
) -> Result<(StatusCode, Json<StoredResult>), ApiError> {
    let result = persistent_results::record_attributed(
        &pool,
        identifier(&project)?,
        identifier(&run)?,
        &case,
        body(request)?,
        request_attribution(
            actor.as_ref().map(|a| &a.0),
            identity.as_ref().and_then(|i| i.0.0.as_deref()),
        )?,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(result)))
}
async fn overwrite_result(
    State(pool): State<PgPool>,
    identity: Option<Extension<IdentityFile>>,
    actor: Option<Extension<auth::Actor>>,
    Path((project, run, case)): Path<(String, String, String)>,
    request: Result<Json<OverwriteResult>, JsonRejection>,
) -> Result<Json<StoredResult>, ApiError> {
    Ok(Json(
        persistent_results::overwrite_attributed(
            &pool,
            identifier(&project)?,
            identifier(&run)?,
            &case,
            body(request)?,
            request_attribution(
                actor.as_ref().map(|a| &a.0),
                identity.as_ref().and_then(|i| i.0.0.as_deref()),
            )?,
        )
        .await?,
    ))
}
async fn close_run(
    State(pool): State<PgPool>,
    Path((project, run)): Path<(String, String)>,
    request: Result<Json<Empty>, JsonRejection>,
) -> Result<Json<StoredRun>, ApiError> {
    body(request)?;
    Ok(Json(
        persistent_results::close(&pool, identifier(&project)?, identifier(&run)?).await?,
    ))
}

pub struct LocalService {
    auth_mode: auth::AuthMode,
    listener: TcpListener,
    pool: PgPool,
    identity_file: Option<std::path::PathBuf>,
    git_cache_dir: Option<std::path::PathBuf>,
}

impl LocalService {
    /// No endpoint is served before connection and migration verification pass.
    pub async fn start(config: ServiceConfig) -> Result<Self, ServiceError> {
        let listener = TcpListener::bind(config.listen)
            .await
            .map_err(|_| ServiceError::BindFailed)?;
        let pool = connect_and_migrate(&config).await?;
        Ok(Self {
            listener,
            pool,
            identity_file: None,
            git_cache_dir: config.git_cache_dir,
            auth_mode: config.auth_mode,
        })
    }

    /// Explicit per-process configuration, useful to embedders and isolated tests.
    pub fn with_identity_file(mut self, path: std::path::PathBuf) -> Self {
        self.identity_file = Some(path);
        self
    }

    pub fn local_address(&self) -> Result<SocketAddr, ServiceError> {
        self.listener
            .local_addr()
            .map_err(|_| ServiceError::BindFailed)
    }

    /// Stop accepting connections, drain requests, then close the pool. An
    /// injected future makes the same shutdown path testable on Windows/Linux.
    pub async fn serve(
        self,
        shutdown: impl Future<Output = Result<(), ServiceError>> + Send + 'static,
    ) -> Result<(), ServiceError> {
        let (sent, mut received) = oneshot::channel();
        let events = if self.auth_mode == auth::AuthMode::Local {
            Some(crate::live_events::Feed::postgres(&self.pool))
        } else {
            None
        };
        let stopping = events.clone();
        let mut app = router(self.pool.clone());
        if let Some(events) = &events {
            app = app.merge(crate::viewer::live::service_router(
                self.pool.clone(),
                self.local_address()?,
                self.identity_file.clone(),
                events.clone(),
            ));
        }
        let app = app
            .layer(Extension(IdentityFile(self.identity_file.clone())))
            .layer(Extension(GitCacheRoot(self.git_cache_dir.clone())))
            .layer(Extension(self.auth_mode));
        let server = axum::serve(self.listener, app)
            .with_graceful_shutdown(async move {
                let result = shutdown.await;
                if let Some(stopping) = stopping {
                    stopping.shutdown();
                }
                let _ = sent.send(result);
            })
            .into_future();
        tokio::pin!(server);
        let result = tokio::select! {
            result = &mut server => {
                result.map_err(|_| ServiceError::ServeFailed)
                    .and(received.try_recv().unwrap_or(Ok(())))
            }
            signal = &mut received => {
                let drained = timeout(DRAIN_TIMEOUT, &mut server).await
                    .map_err(|_| ServiceError::ShutdownTimedOut)
                    .and_then(|result| result.map_err(|_| ServiceError::ServeFailed));
                signal.unwrap_or(Err(ServiceError::SignalFailed)).and(drained)
            }
        };
        if let Some(events) = events {
            events.shutdown();
        }
        let closed = timeout(CONNECT_TIMEOUT, self.pool.close())
            .await
            .map_err(|_| ServiceError::ShutdownTimedOut);
        result.and(closed)
    }
}

pub(crate) async fn shutdown_signal() -> Result<(), ServiceError> {
    #[cfg(unix)]
    {
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .map_err(|_| ServiceError::SignalFailed)?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => result.map_err(|_| ServiceError::SignalFailed),
            _ = terminate.recv() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c()
        .await
        .map_err(|_| ServiceError::SignalFailed)
}

/// Construct the runtime only for `serve`; validation/init stay synchronous.
pub fn run_from_env() -> Result<(), ServiceError> {
    let config = ServiceConfig::from_env()?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| ServiceError::RuntimeFailed)?;
    let result = runtime.block_on(async {
        let service = LocalService::start(config).await?;
        println!("qar listening on http://{}", service.local_address()?);
        service.serve(shutdown_signal()).await
    });
    // A dropped HTTP request cannot cancel an already-running blocking Git
    // subprocess. Bound runtime teardown rather than wait forever for it.
    runtime.shutdown_timeout(CONNECT_TIMEOUT);
    result
}

/// Administrator tools use database credentials, not project bearer tokens.
pub async fn admin_pool_from_env() -> Result<(PgPool, Option<std::path::PathBuf>), ServiceError> {
    let config = ServiceConfig::from_env()?;
    let pool = connect_and_migrate(&config).await?;
    Ok((pool, config.git_cache_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    #[test]
    fn configuration_rejects_public_binding_and_never_formats_credentials() {
        assert_eq!(
            ServiceConfig::from_values(None, None).unwrap_err(),
            ServiceError::MissingDatabaseUrl
        );
        assert_eq!(
            ServiceConfig::from_values(Some("secret-is-not-a-url"), None).unwrap_err(),
            ServiceError::InvalidDatabaseUrl
        );
        for listen in ["0.0.0.0:8080", "[::]:8080", "192.168.1.10:8080"] {
            assert_eq!(
                ServiceConfig::from_values(
                    Some("postgres://user:secret@localhost/qar"),
                    Some(listen)
                )
                .unwrap_err(),
                ServiceError::NonLoopbackAddress
            );
        }
        for listen in ["127.0.0.1:8080", "[::1]:8080"] {
            let config = ServiceConfig::from_values(
                Some("postgres://user:secret@localhost/qar"),
                Some(listen),
            )
            .unwrap();
            assert!(!format!("{config:?}").contains("secret"));
            assert!(config.listen_address().ip().is_loopback());
        }
    }

    #[tokio::test]
    async fn liveness_is_independent_of_database_and_readiness_fails_after_pool_closes() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://localhost/qar")
            .unwrap();
        pool.close().await;
        let app = router(pool);
        let live = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/health/live")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(live.status(), StatusCode::OK);
        let ready = app
            .oneshot(
                Request::builder()
                    .uri("/health/ready")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ready.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = to_bytes(ready.into_body(), 1024).await.unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["code"], "database_unavailable");
    }

    #[tokio::test]
    async fn pilot_routes_reject_browser_and_invalid_mutations_before_storage() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://localhost/qar")
            .unwrap();
        pool.close().await;
        let app = router(pool);
        let path = "/api/projects/00000000-0000-4000-8000-000000000001/runs";
        for (content_type, payload, expected) in [
            (None, "{}", StatusCode::BAD_REQUEST),
            (
                Some("application/json"),
                "{\"unknown_source_field\":\"HEAD\"}",
                StatusCode::BAD_REQUEST,
            ),
        ] {
            let mut request = Request::builder().method("POST").uri(path);
            if let Some(content_type) = content_type {
                request = request.header("content-type", content_type);
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::from(payload)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(path)
                    .header("Origin", "http://example.invalid")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn allocation_route_rejects_browser_and_invalid_input_before_storage() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://localhost/qar")
            .unwrap();
        pool.close().await;
        let app = router(pool);
        let path = "/api/projects/00000000-0000-4000-8000-000000000001/ids/allocate";
        for (origin, payload, expected) in [
            (
                false,
                r#"{"repository_path":".","minimum_exclusive":"0","count":0}"#,
                StatusCode::BAD_REQUEST,
            ),
            (
                false,
                r#"{"repository_path":".","minimum_exclusive":"0","count":1,"extra":true}"#,
                StatusCode::BAD_REQUEST,
            ),
            (
                true,
                r#"{"repository_path":".","minimum_exclusive":"0","count":1}"#,
                StatusCode::FORBIDDEN,
            ),
        ] {
            let mut request = Request::builder()
                .method("POST")
                .uri(path)
                .header("content-type", "application/json");
            if origin {
                request = request.header("Origin", "http://example.invalid");
            }
            let response = app
                .clone()
                .oneshot(request.body(Body::from(payload)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
    }

    #[tokio::test]
    async fn unreachable_database_fails_startup_with_redacted_error() {
        let reserved = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = reserved.local_addr().unwrap().port();
        // Reserved but never accepted: no database can occupy this port during the test.
        let database = format!("postgres://user:secret@127.0.0.1:{port}/qar");
        let config = ServiceConfig::from_values(Some(&database), Some("127.0.0.1:0")).unwrap();
        let error = match LocalService::start(config).await {
            Ok(_) => panic!("Unexpected database"),
            Err(error) => error,
        };
        assert_eq!(error, ServiceError::DatabaseUnavailable);
        assert!(!error.to_string().contains("secret"));
    }
}
