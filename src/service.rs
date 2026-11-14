//! Localhost HTTP/PostgreSQL foundation. No project/run API is implemented yet.

use std::{
    env, fmt,
    future::{Future, IntoFuture},
    net::SocketAddr,
    str::FromStr,
    time::Duration,
};

use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use serde_json::{Value, json};
use sqlx::{
    ConnectOptions, PgPool, SqlSafeStr,
    migrate::{Migration, MigrationType, Migrator},
    postgres::{PgConnectOptions, PgPoolOptions},
};
use tokio::{net::TcpListener, sync::oneshot, time::timeout};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const READY_TIMEOUT: Duration = Duration::from_secs(2);
const MIGRATE_TIMEOUT: Duration = Duration::from_secs(15);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(10);

/// Parsed connection settings; Debug deliberately omits all database details.
pub struct ServiceConfig {
    connection: PgConnectOptions,
    listen: SocketAddr,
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
        Self::from_values(Some(&database), listen.as_deref())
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
        Ok(Self { connection, listen })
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
    Migrator::with_migrations(vec![Migration::new(
        1,
        "service foundation".into(),
        MigrationType::Simple,
        include_str!("../migrations/0001_service_foundation.sql").into_sql_str(),
        false,
    )])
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
        .with_state(pool)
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

pub struct LocalService {
    listener: TcpListener,
    pool: PgPool,
}

impl LocalService {
    /// No endpoint is served before connection and migration verification pass.
    pub async fn start(config: ServiceConfig) -> Result<Self, ServiceError> {
        let listener = TcpListener::bind(config.listen)
            .await
            .map_err(|_| ServiceError::BindFailed)?;
        let pool = connect_and_migrate(&config).await?;
        Ok(Self { listener, pool })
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
        let server = axum::serve(self.listener, router(self.pool.clone()))
            .with_graceful_shutdown(async move {
                let _ = sent.send(shutdown.await);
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
        let closed = timeout(CONNECT_TIMEOUT, self.pool.close())
            .await
            .map_err(|_| ServiceError::ShutdownTimedOut);
        result.and(closed)
    }
}

async fn shutdown_signal() -> Result<(), ServiceError> {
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
    runtime.block_on(async {
        let service = LocalService::start(config).await?;
        println!("qar listening on http://{}", service.local_address()?);
        service.serve(shutdown_signal()).await
    })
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
