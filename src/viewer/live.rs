//! Loopback viewer for one standalone run directory.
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
use std::{future::IntoFuture, net::SocketAddr, path::PathBuf, time::Duration};
use uuid::Uuid;

mod delivery;
use delivery::{events, updates};

#[derive(Clone)]
pub(super) struct Ui {
    path: PathBuf,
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
    async fn header(&self, run: Uuid) -> Result<super::Header, ApiError> {
        let path = self.path.clone();
        blocking(move || {
            crate::directory::view_manifest(&path, Some(run))
                .map(|m| super::Header::from_manifest(&m))
                .map_err(portable_error)
        })
        .await
    }
    async fn document(&self, run: Uuid, index: usize) -> Result<Bundle, ApiError> {
        let path = self.path.clone();
        blocking(move || crate::directory::view_document(&path, run, index).map_err(portable_error))
            .await
    }
    async fn case(&self, run: Uuid, id: &str) -> Result<CaseState, ApiError> {
        if !crate::identity::valid_id(id) {
            return Err(invalid());
        }
        let path = self.path.clone();
        let id = id.to_owned();
        blocking(move || {
            let m = crate::directory::view_manifest(&path, Some(run)).map_err(portable_error)?;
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
    async fn save(&self, run: Uuid, id: &str, request: Save) -> Result<ResultRecord, ApiError> {
        if !crate::identity::valid_id(id)
            || request
                .expected_revision
                .is_some_and(|revision| revision == 0 || revision > i64::MAX as u64)
        {
            return Err(invalid());
        }
        let path = self.path.clone();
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
                    attribution: crate::local_identity::for_write_from(identity_file.as_deref())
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
        .route("/ui/local/{run}", get(workspace))
        .route("/ui/local/{run}/state", get(state))
        .route("/ui/local/{run}/document/{index}", get(document))
        .route("/ui/local/{run}/case/{id}", get(case).post(save))
        .route("/ui/local/{run}/updates", get(updates))
        .route("/ui/local/{run}/events", get(events))
        .route_layer(middleware::from_fn_with_state(ui.clone(), guard))
        .with_state(ui)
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
async fn workspace(State(ui): State<Ui>, Path(run): Path<Uuid>) -> Result<Html<String>, ApiError> {
    let header = ui.header(run).await?;
    let base = format!("/ui/local/{run}");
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
    Path(run): Path<Uuid>,
) -> Result<Json<super::Header>, ApiError> {
    Ok(Json(ui.header(run).await?))
}
async fn document(
    State(ui): State<Ui>,
    Path((run, index)): Path<(Uuid, usize)>,
) -> Result<Html<String>, ApiError> {
    let bundle = ui.document(run, index).await?;
    blocking(move || Ok(Html(super::document_page(&bundle, 0, true)))).await
}
async fn case(
    State(ui): State<Ui>,
    Path((run, id)): Path<(Uuid, String)>,
) -> Result<Json<CaseState>, ApiError> {
    Ok(Json(ui.case(run, &id).await?))
}
async fn save(
    State(ui): State<Ui>,
    Path((run, id)): Path<(Uuid, String)>,
    body: Result<Json<Save>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<ResultRecord>, ApiError> {
    let Json(request) = body.map_err(|_| invalid())?;
    Ok(Json(ui.save(run, &id, request).await?))
}

/// Serve one directory on loopback. The caller supplies shutdown for tests.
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
                path,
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
        let header=server.ui.header(server.run).await.map_err(|e|e.code.to_owned())?;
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
