//! Shared localhost UI transport. PostgreSQL and a single run directory use the
//! same renderer/HTTP contract; each backend retains its own transaction rules.
#[cfg(feature = "shared-service")]
use crate::portable::{Case, Document, ExecutionVersion, Manifest};
#[cfg(feature = "shared-service")]
use crate::service::{catalogs::storage, results};
use crate::{
    ResultStatus,
    http_error::{ApiError, failure, identity_error, missing},
    portable::{Bundle, ResultRecord, ResultUpdate, SourceUpdate},
};
use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::StatusCode,
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
#[cfg(feature = "shared-service")]
use sqlx::PgPool;
use std::{future::IntoFuture, net::SocketAddr, path::PathBuf, time::Duration};
use uuid::Uuid;

mod delivery;
use delivery::{events, updates};

#[derive(Clone)]
enum Backend {
    #[cfg(feature = "shared-service")]
    Postgres(PgPool),
    Directory(PathBuf),
}
#[derive(Clone)]
pub(super) struct Ui {
    backend: Backend,
    origin: String,
    token: String,
    identity_file: Option<PathBuf>,
    events: crate::live_events::Feed,
}
fn origin(address: SocketAddr) -> String {
    if address.port() != 80 {
        return format!("http://{address}");
    }
    match address.ip() {
        std::net::IpAddr::V4(ip) => format!("http://{ip}"),
        std::net::IpAddr::V6(ip) => format!("http://[{ip}]"),
    }
}

fn portable_error(cause: crate::portable::Error) -> ApiError {
    if matches!(
        cause.code,
        "identity_not_configured" | "identity_configuration" | "invalid_identity"
    ) {
        return identity_error(cause);
    }
    let status = match cause.code {
        "run_not_found" | "unknown_case" => StatusCode::NOT_FOUND,
        "run_closed" | "local_busy" | "result_exists" | "result_missing" | "revision_conflict"
        | "revision_exhausted" => StatusCode::CONFLICT,
        "local_io" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    };
    failure(
        status,
        cause.code,
        "Local operation rejected; inspect current state and retry explicitly",
    )
}
fn invalid() -> ApiError {
    failure(
        StatusCode::BAD_REQUEST,
        "invalid_request",
        "Invalid viewer request",
    )
}
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(job).await.map_err(|_| {
        failure(
            StatusCode::INTERNAL_SERVER_ERROR,
            "worker_failed",
            "Viewer worker failed",
        )
    })?
}
impl Ui {
    fn project(&self, project: &str) -> Result<Uuid, ApiError> {
        Uuid::parse_str(project).map_err(|_| invalid())
    }
    async fn header(&self, project: &str, run: Uuid) -> Result<super::Header, ApiError> {
        match &self.backend {
            #[cfg(feature = "shared-service")]
            Backend::Postgres(pool) => pg_header(pool, self.project(project)?, run).await,
            Backend::Directory(path) => {
                if project != "local" {
                    return Err(missing());
                }
                let path = path.clone();
                blocking(move || {
                    crate::directory::view_manifest(&path, Some(run))
                        .map(|m| super::Header::from_manifest(&m))
                        .map_err(portable_error)
                })
                .await
            }
        }
    }
    async fn document(&self, project: &str, run: Uuid, index: usize) -> Result<Bundle, ApiError> {
        match &self.backend {
            #[cfg(feature = "shared-service")]
            Backend::Postgres(pool) => pg_document(pool, self.project(project)?, run, index).await,
            Backend::Directory(path) => {
                if project != "local" {
                    return Err(missing());
                }
                let path = path.clone();
                blocking(move || {
                    crate::directory::view_document(&path, run, index).map_err(portable_error)
                })
                .await
            }
        }
    }
    async fn case(&self, project: &str, run: Uuid, id: &str) -> Result<CaseState, ApiError> {
        if !crate::identity::valid_id(id) {
            return Err(invalid());
        }
        match &self.backend {
            #[cfg(feature = "shared-service")]
            Backend::Postgres(pool) => pg_case(pool, self.project(project)?, run, id).await,
            Backend::Directory(path) => {
                if project != "local" {
                    return Err(missing());
                }
                let path = path.clone();
                let id = id.to_owned();
                blocking(move || {
                    let m = crate::directory::view_manifest(&path, Some(run))
                        .map_err(portable_error)?;
                    if !m.cases.iter().any(|case| case.id == id) {
                        return Err(missing());
                    }
                    Ok(CaseState {
                        closed: m.closed_at.is_some(),
                        result: m.results.into_iter().find(|r| r.case_id == id),
                    })
                })
                .await
            }
        }
    }
    async fn save(
        &self,
        project: &str,
        run: Uuid,
        id: &str,
        request: Save,
    ) -> Result<ResultRecord, ApiError> {
        if !crate::identity::valid_id(id)
            || request
                .expected_revision
                .is_some_and(|revision| revision == 0 || revision > i64::MAX as u64)
        {
            return Err(invalid());
        }
        match &self.backend {
            #[cfg(feature = "shared-service")]
            Backend::Postgres(pool) => {
                let project = self.project(project)?;
                let saved = if let Some(revision) = request.expected_revision {
                    results::overwrite_attributed(
                        pool,
                        project,
                        run,
                        id,
                        results::OverwriteResult {
                            status: request.status,
                            details: request.details,
                            expected_revision: i64::try_from(revision).map_err(|_| invalid())?,
                        },
                        crate::service::local_attribution(self.identity_file.as_deref())?,
                    )
                    .await?
                } else {
                    results::record_attributed(
                        pool,
                        project,
                        run,
                        id,
                        results::RecordResult {
                            status: request.status,
                            details: request.details,
                        },
                        crate::service::local_attribution(self.identity_file.as_deref())?,
                    )
                    .await?
                };
                Ok(ResultRecord {
                    case_id: saved.case_id,
                    status: saved.status,
                    details: saved.details,
                    revision: saved.revision as u64,
                    execution_version: ExecutionVersion::Unknown,
                    execution_source: None,
                    attribution: saved.attribution,
                })
            }
            Backend::Directory(path) => {
                if project != "local" {
                    return Err(missing());
                }
                let path = path.clone();
                let id = id.to_owned();
                let identity_file = self.identity_file.clone();
                blocking(move || {
                    crate::directory::write_result_for(
                        &path,
                        Some(run),
                        &id,
                        ResultUpdate {
                            status: request.status,
                            details: request.details,
                            expected: request.expected_revision,
                            attribution: crate::local_identity::for_write_from(
                                identity_file.as_deref(),
                            )
                            .map(Some)
                            .map_err(portable_error)?,
                            source: SourceUpdate::Viewer,
                        },
                    )
                    .map_err(portable_error)
                })
                .await
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Save {
    status: ResultStatus,
    details: Option<serde_json::Value>,
    expected_revision: Option<u64>,
}
#[derive(Serialize)]
struct CaseState {
    closed: bool,
    result: Option<ResultRecord>,
}

fn routes(ui: Ui) -> Router {
    Router::new()
        .route("/ui/{project}/{run}", get(workspace))
        .route("/ui/{project}/{run}/state", get(state))
        .route("/ui/{project}/{run}/document/{index}", get(document))
        .route("/ui/{project}/{run}/case/{id}", get(case).post(save))
        .route("/ui/{project}/{run}/updates", get(updates))
        .route("/ui/{project}/{run}/events", get(events))
        .route_layer(middleware::from_fn_with_state(ui.clone(), guard))
        .with_state(ui)
}
#[cfg(feature = "shared-service")]
pub(crate) fn service_router(
    pool: PgPool,
    address: SocketAddr,
    identity_file: Option<PathBuf>,
    events: crate::live_events::Feed,
) -> Router {
    routes(Ui {
        backend: Backend::Postgres(pool),
        origin: origin(address),
        token: Uuid::new_v4().to_string(),
        identity_file,
        events,
    })
}

async fn guard(State(ui): State<Ui>, request: Request, next: Next) -> Response {
    let host = request.headers().get("host").and_then(|h| h.to_str().ok());
    let origin = request
        .headers()
        .get("origin")
        .and_then(|h| h.to_str().ok());
    let cross_site = request
        .headers()
        .get("sec-fetch-site")
        .is_some_and(|h| h == "cross-site");
    let write =
        request.method() != axum::http::Method::GET && request.method() != axum::http::Method::HEAD;
    if host != ui.origin.strip_prefix("http://")
        || cross_site
        || origin.is_some_and(|o| o != ui.origin)
        || (write
            && (origin != Some(ui.origin.as_str())
                || request
                    .headers()
                    .get("x-qar-token")
                    .and_then(|h| h.to_str().ok())
                    != Some(ui.token.as_str())))
    {
        return failure(
            StatusCode::FORBIDDEN,
            "viewer_request_rejected",
            "Viewer requires its own localhost origin and request token",
        )
        .into_response();
    }
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    response
        .headers_mut()
        .insert("x-content-type-options", "nosniff".parse().unwrap());
    response.headers_mut().insert(
        "content-security-policy",
        "frame-ancestors 'self'".parse().unwrap(),
    );
    response
}
async fn workspace(
    State(ui): State<Ui>,
    Path((project, run)): Path<(String, Uuid)>,
) -> Result<Html<String>, ApiError> {
    let header = ui.header(&project, run).await?;
    let base = format!("/ui/{project}/{run}");
    Ok(Html(
        super::workspace(&header, &base, Some(&ui.token)).replace(
            "connect-src 'self';",
            &format!(
                "connect-src 'self' {};",
                ui.origin.replacen("http:", "ws:", 1)
            ),
        ),
    ))
}
async fn state(
    State(ui): State<Ui>,
    Path((project, run)): Path<(String, Uuid)>,
) -> Result<Json<super::Header>, ApiError> {
    Ok(Json(ui.header(&project, run).await?))
}
async fn document(
    State(ui): State<Ui>,
    Path((project, run, index)): Path<(String, Uuid, usize)>,
) -> Result<Html<String>, ApiError> {
    let bundle = ui.document(&project, run, index).await?;
    blocking(move || Ok(Html(super::document_page(&bundle, 0, true)))).await
}
async fn case(
    State(ui): State<Ui>,
    Path((project, run, id)): Path<(String, Uuid, String)>,
) -> Result<Json<CaseState>, ApiError> {
    Ok(Json(ui.case(&project, run, &id).await?))
}
async fn save(
    State(ui): State<Ui>,
    Path((project, run, id)): Path<(String, Uuid, String)>,
    body: Result<Json<Save>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ResultRecord>, ApiError> {
    let Json(request) = body.map_err(|_| invalid())?;
    Ok(Json(ui.save(&project, run, &id, request).await?))
}

#[cfg(feature = "shared-service")]
async fn pg_header(pool: &PgPool, project: Uuid, run: Uuid) -> Result<super::Header, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    let row:Option<(Uuid,String,bool,Option<String>)>=sqlx::query_as("SELECT c.id,c.commit_id,r.closed_at IS NOT NULL,r.name FROM runs r JOIN catalogs c ON c.id=r.starting_catalog_id WHERE r.project_id=$1 AND r.id=$2")
        .bind(project).bind(run).fetch_optional(&mut *tx).await.map_err(storage)?;
    let (catalog, commit_id, closed, name) = row.ok_or_else(missing)?;
    let files: Vec<String> = sqlx::query_scalar(
        "SELECT path FROM catalog_documents WHERE catalog_id=$1 ORDER BY path COLLATE \"C\"",
    )
    .bind(catalog)
    .fetch_all(&mut *tx)
    .await
    .map_err(storage)?;
    let counts:(i64,i64,i64,i64,i64)=sqlx::query_as("SELECT count(*) FILTER (WHERE rr.status='passed'),count(*) FILTER (WHERE rr.status='failed'),count(*) FILTER (WHERE rr.status='skipped'),count(*) FILTER (WHERE rr.status='blocked'),count(*) FILTER (WHERE rr.case_id IS NULL OR rr.status='not_run') FROM catalog_cases cc LEFT JOIN run_results rr ON rr.run_id=$1 AND rr.case_id=cc.case_id WHERE cc.catalog_id=$2")
        .bind(run).bind(catalog).fetch_one(&mut *tx).await.map_err(storage)?;
    let counts = [counts.0, counts.1, counts.2, counts.3, counts.4].map(|c| c as usize);
    tx.commit().await.map_err(storage)?;
    Ok(super::Header {
        id: run,
        name,
        commit_id,
        closed,
        files,
        counts,
    })
}
#[cfg(feature = "shared-service")]
type ResultRow = (String, String, Option<String>, i64, Option<String>);
#[cfg(feature = "shared-service")]
fn record(row: ResultRow) -> Result<ResultRecord, ApiError> {
    Ok(ResultRecord {
        case_id: row.0,
        status: serde_json::from_value(serde_json::Value::String(row.1)).map_err(|_| invalid())?,
        details: row
            .2
            .map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(|_| invalid())?,
        revision: u64::try_from(row.3).map_err(|_| invalid())?,
        execution_version: ExecutionVersion::Unknown,
        execution_source: None,
        attribution: row
            .4
            .map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(|_| invalid())?,
    })
}
#[cfg(feature = "shared-service")]
async fn pg_case(pool: &PgPool, project: Uuid, run: Uuid, id: &str) -> Result<CaseState, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    let closed:Option<bool>=sqlx::query_scalar("SELECT r.closed_at IS NOT NULL FROM runs r JOIN catalog_cases cc ON cc.catalog_id=r.starting_catalog_id AND cc.case_id=$3 WHERE r.project_id=$1 AND r.id=$2")
        .bind(project).bind(run).bind(id).fetch_optional(&mut *tx).await.map_err(storage)?;
    let closed = closed.ok_or_else(missing)?;
    let result:Option<ResultRow>=sqlx::query_as("SELECT case_id,status,details::text,revision,attribution::text FROM run_results WHERE run_id=$1 AND case_id=$2").bind(run).bind(id).fetch_optional(&mut *tx).await.map_err(storage)?;
    tx.commit().await.map_err(storage)?;
    Ok(CaseState {
        closed,
        result: result.map(record).transpose()?,
    })
}
#[cfg(feature = "shared-service")]
async fn pg_document(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    index: usize,
) -> Result<Bundle, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    type RunRow = (
        Uuid,
        String,
        String,
        i32,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let row:Option<RunRow>=sqlx::query_as("SELECT c.id,c.commit_id,c.managed_directory,c.index_version,to_char(r.created_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),to_char(r.closed_at AT TIME ZONE 'UTC','YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),r.origin_commit_id,r.name,r.source_branch FROM runs r JOIN catalogs c ON c.id=r.starting_catalog_id WHERE r.project_id=$1 AND r.id=$2")
        .bind(project).bind(run).fetch_optional(&mut *tx).await.map_err(storage)?;
    let (
        catalog,
        commit_id,
        managed_directory,
        index_version,
        created_at,
        closed_at,
        origin_commit_id,
        name,
        source_branch,
    ) = row.ok_or_else(missing)?;
    let doc:Option<(String,Vec<u8>)>=sqlx::query_as("SELECT d.path,v.source_bytes FROM catalog_documents d JOIN document_versions v ON v.id=d.document_version_id WHERE d.catalog_id=$1 ORDER BY d.path COLLATE \"C\" LIMIT 1 OFFSET $2")
        .bind(catalog).bind(i64::try_from(index).map_err(|_|invalid())?).fetch_optional(&mut *tx).await.map_err(storage)?;
    let (path, bytes) = doc.ok_or_else(missing)?;
    let hash = crate::portable::hash(&bytes);
    let source = String::from_utf8(bytes).map_err(|_| invalid())?;
    let rows:Vec<(String,i64,i64)>=sqlx::query_as("SELECT case_id,source_start,source_end FROM catalog_cases WHERE catalog_id=$1 AND document_path=$2 ORDER BY source_start")
        .bind(catalog).bind(&path).fetch_all(&mut *tx).await.map_err(storage)?;
    let cases = rows
        .into_iter()
        .map(|(id, start, end)| {
            Ok(Case {
                id,
                document_path: path.clone(),
                source_start: usize::try_from(start).map_err(|_| invalid())?,
                source_end: usize::try_from(end).map_err(|_| invalid())?,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    let rows:Vec<ResultRow>=sqlx::query_as("SELECT rr.case_id,rr.status,rr.details::text,rr.revision,rr.attribution::text FROM run_results rr JOIN catalog_cases cc ON cc.catalog_id=rr.catalog_id AND cc.case_id=rr.case_id WHERE rr.run_id=$1 AND cc.document_path=$2")
        .bind(run).bind(&path).fetch_all(&mut *tx).await.map_err(storage)?;
    let results: Vec<ResultRecord> = rows.into_iter().map(record).collect::<Result<_, _>>()?;
    tx.commit().await.map_err(storage)?;
    let bundle = Bundle {
        manifest: Manifest {
            format_version: if results
                .iter()
                .any(|r| r.attribution.as_ref().is_some_and(|a| a.requires_v5()))
            {
                5
            } else if source_branch.is_some() {
                4
            } else if name.is_some() {
                3
            } else if results.iter().any(|r| r.attribution.is_some()) {
                2
            } else {
                1
            },
            id: run,
            name,
            commit_id,
            origin_commit_id,
            source_branch,
            managed_directory,
            index_version: index_version as u32,
            created_at,
            closed_at,
            documents: vec![Document {
                path,
                hash: hash.clone(),
            }],
            cases,
            results,
        },
        sources: std::collections::BTreeMap::from([(hash, source)]),
    };
    blocking(move || {
        bundle.validate().map_err(portable_error)?;
        Ok(bundle)
    })
    .await
}

/// Serve one directory without PostgreSQL. The caller supplies shutdown for tests.
pub struct LocalViewer {
    listener: tokio::net::TcpListener,
    ui: Ui,
    run: Uuid,
}
impl LocalViewer {
    pub async fn start(path: PathBuf, address: SocketAddr) -> Result<Self, String> {
        if !address.ip().is_loopback() {
            return Err("Viewer supports loopback addresses only".into());
        }
        let selected = path.clone();
        let run = blocking(move || {
            crate::directory::view_manifest(&selected, None)
                .map(|m| m.id)
                .map_err(portable_error)
        })
        .await
        .map_err(|e| e.code.to_owned())?;
        let listener = tokio::net::TcpListener::bind(address)
            .await
            .map_err(|e| e.to_string())?;
        let origin = origin(listener.local_addr().map_err(|e| e.to_string())?);
        Ok(Self {
            listener,
            ui: Ui {
                events: crate::live_events::Feed::directory(path.clone()),
                backend: Backend::Directory(path),
                origin,
                token: Uuid::new_v4().to_string(),
                identity_file: None,
            },
            run,
        })
    }
    pub fn url(&self) -> String {
        format!("{}/ui/local/{}", self.ui.origin, self.run)
    }
    pub fn with_identity_file(mut self, path: PathBuf) -> Self {
        self.ui.identity_file = Some(path);
        self
    }
    pub async fn serve(
        self,
        shutdown: impl std::future::Future<Output = ()> + Send + 'static,
    ) -> Result<(), String> {
        let (sent, mut received) = tokio::sync::oneshot::channel();
        let events = self.ui.events.clone();
        let stopping = events.clone();
        let server = axum::serve(self.listener, routes(self.ui))
            .with_graceful_shutdown(async move {
                shutdown.await;
                stopping.shutdown();
                let _ = sent.send(());
            })
            .into_future();
        tokio::pin!(server);
        let result = tokio::select! {
            result=&mut server=>result.map_err(|e|e.to_string()),
            _=&mut received=>tokio::time::timeout(Duration::from_secs(10),&mut server).await
                .map_err(|_|"Viewer shutdown exceeded 10 seconds".to_owned())?.map_err(|e|e.to_string()),
        };
        events.shutdown();
        result
    }
}
pub fn run_directory(path: PathBuf) -> Result<(), String> {
    run_directory_open(path, false, false)
}

fn launch_browser(url: &str) {
    use std::process::{Command, Stdio};
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("rundll32.exe");
        command
            .arg("url.dll,FileProtocolHandler")
            .creation_flags(0x08000000);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let mut command = Command::new("xdg-open");
    match command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let url = url.to_owned();
            std::thread::spawn(move || {
                if !child.wait().is_ok_and(|status| status.success()) {
                    eprintln!("Browser launch failed; open {url} manually");
                }
            });
        }
        Err(_) => eprintln!("Browser launcher unavailable; open {url} manually"),
    }
}

/// Foreground helper; launch errors leave a usable printed URL and saved run.
pub fn run_directory_open(path: PathBuf, browser: bool, json: bool) -> Result<(), String> {
    let address = std::env::var("QAR_LOCAL_LISTEN_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:0".into())
        .parse()
        .map_err(|_| "QAR_LOCAL_LISTEN_ADDR must be numeric loopback IP:port")?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let result = runtime.block_on(async {
        let server = LocalViewer::start(path.clone(), address).await?;
        let header=server.ui.header("local",server.run).await.map_err(|e|e.code.to_owned())?;
        let url=server.url();
        if json {
            println!("{}",serde_json::json!({"id":server.run,"name":header.name,"path":path,"commit_id":header.commit_id,"state":if header.closed {"closed"}else{"open"},"url":url}));
        } else {
            println!("Run {} at {}\nOpen {url}\nStop the temporary viewer with Ctrl+C; saved results remain on disk.",header.name.as_deref().unwrap_or(&server.run.to_string()),path.display());
        }
        std::io::Write::flush(&mut std::io::stdout()).map_err(|e|e.to_string())?;
        if browser { launch_browser(&url); }
        server
            .serve(async {
                let _ = crate::shutdown::signal().await;
            })
            .await
    });
    runtime.shutdown_timeout(Duration::from_secs(5));
    result
}
