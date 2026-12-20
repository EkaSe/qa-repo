//! Scoped metadata reads and bounded live-notification connections.
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct UpdateQuery {
    document: Option<usize>,
}
#[derive(Serialize)]
pub(super) struct Updates {
    counts: [usize; 5],
    closed: bool,
    document_hash: Option<String>,
    results: Vec<ResultRecord>,
}
pub(super) async fn updates(
    State(ui): State<Ui>,
    Path((project, run)): Path<(String, Uuid)>,
    query: Result<axum::extract::Query<UpdateQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Updates>, ApiError> {
    let index = query.map_err(|_| invalid())?.0.document;
    let state = match &ui.backend {
        #[cfg(feature = "shared-service")]
        Backend::Postgres(pool) => pg_updates(pool, ui.project(&project)?, run, index).await?,
        Backend::Directory(path) => {
            if project != "local" {
                return Err(missing());
            }
            let path = path.clone();
            blocking(move || {
                let manifest =
                    crate::directory::view_manifest(&path, Some(run)).map_err(portable_error)?;
                let mut state = Updates {
                    counts: manifest.progress_counts(),
                    closed: manifest.closed_at.is_some(),
                    document_hash: None,
                    results: Vec::new(),
                };
                if let Some(index) = index {
                    let document = manifest.documents.get(index).ok_or_else(missing)?;
                    state.document_hash = Some(document.hash.clone());
                    let ids: std::collections::HashSet<_> = manifest
                        .cases
                        .iter()
                        .filter(|c| c.document_path == document.path)
                        .map(|c| &c.id)
                        .collect();
                    state.results = manifest
                        .results
                        .iter()
                        .filter(|r| ids.contains(&r.case_id))
                        .cloned()
                        .collect();
                }
                Ok(state)
            })
            .await?
        }
    };
    Ok(Json(state))
}

#[cfg(feature = "shared-service")]
async fn pg_updates(
    pool: &PgPool,
    project: Uuid,
    run: Uuid,
    index: Option<usize>,
) -> Result<Updates, ApiError> {
    let mut tx = pool.begin().await.map_err(storage)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(storage)?;
    let (catalog, closed): (Uuid, bool) = sqlx::query_as(
        "SELECT starting_catalog_id,closed_at IS NOT NULL FROM runs WHERE project_id=$1 AND id=$2",
    )
    .bind(project)
    .bind(run)
    .fetch_optional(&mut *tx)
    .await
    .map_err(storage)?
    .ok_or_else(missing)?;
    let counts: (i64,i64,i64,i64,i64) = sqlx::query_as("SELECT count(*) FILTER (WHERE rr.status='passed'),count(*) FILTER (WHERE rr.status='failed'),count(*) FILTER (WHERE rr.status='skipped'),count(*) FILTER (WHERE rr.status='blocked'),count(*) FILTER (WHERE rr.case_id IS NULL OR rr.status='not_run') FROM catalog_cases cc LEFT JOIN run_results rr ON rr.run_id=$1 AND rr.case_id=cc.case_id WHERE cc.catalog_id=$2")
        .bind(run).bind(catalog).fetch_one(&mut *tx).await.map_err(storage)?;
    let mut state = Updates {
        counts: [counts.0, counts.1, counts.2, counts.3, counts.4].map(|c| c as usize),
        closed,
        document_hash: None,
        results: Vec::new(),
    };
    if let Some(index) = index {
        let index = i64::try_from(index).map_err(|_| invalid())?;
        let (path, hash): (String,Vec<u8>) = sqlx::query_as("SELECT d.path,v.content_hash FROM catalog_documents d JOIN document_versions v ON v.id=d.document_version_id WHERE d.catalog_id=$1 ORDER BY d.path COLLATE \"C\" OFFSET $2 LIMIT 1")
            .bind(catalog).bind(index).fetch_optional(&mut *tx).await.map_err(storage)?.ok_or_else(missing)?;
        state.document_hash = Some(hash.iter().map(|b| format!("{b:02x}")).collect());
        let rows: Vec<ResultRow> = sqlx::query_as("SELECT rr.case_id,rr.status,rr.details::text,rr.revision,rr.attribution::text FROM run_results rr JOIN catalog_cases cc ON cc.catalog_id=rr.catalog_id AND cc.case_id=rr.case_id WHERE rr.run_id=$1 AND cc.catalog_id=$2 AND cc.document_path=$3 ORDER BY rr.case_id COLLATE \"C\"")
            .bind(run).bind(catalog).bind(path).fetch_all(&mut *tx).await.map_err(storage)?;
        state.results = rows.into_iter().map(record).collect::<Result<_, _>>()?;
    }
    tx.commit().await.map_err(storage)?;
    Ok(state)
}

pub(super) async fn events(
    State(ui): State<Ui>,
    Path((project, run)): Path<(String, Uuid)>,
    headers: axum::http::HeaderMap,
    socket: axum::extract::ws::WebSocketUpgrade,
) -> Result<Response, ApiError> {
    let protocols: Vec<_> = headers
        .get("sec-websocket-protocol")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .collect();
    if headers.get("origin").and_then(|v| v.to_str().ok()) != Some(ui.origin.as_str())
        || !protocols.contains(&"qar-live")
        || !protocols.contains(&ui.token.as_str())
    {
        return Err(failure(
            StatusCode::FORBIDDEN,
            "viewer_request_rejected",
            "WebSocket requires the viewer origin and request token",
        ));
    }
    let permit = ui.events.slots().try_acquire_owned().map_err(|_| {
        failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "live_capacity",
            "Too many live viewers",
        )
    })?;
    let receiver = ui.events.subscribe(); // Subscribe before validating/initial resync.
    let stopped = ui.events.stopping();
    ui.header(&project, run).await?;
    let project = if project == "local" {
        None
    } else {
        Some(ui.project(&project)?)
    };
    Ok(socket
        .protocols(["qar-live"])
        .write_buffer_size(1024)
        .max_write_buffer_size(4096)
        .max_frame_size(512)
        .max_message_size(512)
        .on_upgrade(move |socket| live_socket(socket, receiver, stopped, project, run, permit)))
}
async fn live_socket(
    mut socket: axum::extract::ws::WebSocket,
    mut receiver: tokio::sync::broadcast::Receiver<Option<crate::live_events::Changed>>,
    mut stopped: tokio::sync::watch::Receiver<bool>,
    project: Option<Uuid>,
    run: Uuid,
    _permit: tokio::sync::OwnedSemaphorePermit,
) {
    use axum::extract::ws::Message;
    let mut interval = tokio::time::interval(Duration::from_secs(30));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if *stopped.borrow() {
            break;
        }
        tokio::select! {
            _ = stopped.changed() => break,
            message = socket.recv() => match message { Some(Ok(Message::Ping(bytes))) => { if tokio::time::timeout(Duration::from_secs(5),socket.send(Message::Pong(bytes))).await.is_err() { break; } }, Some(Ok(Message::Pong(_))) => (), _ => break },
            signal = receiver.recv() => {
                let relevant = match signal {
                    Ok(Some(change)) => Some(change.project) == project && change.run == run,
                    Ok(None) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => true,
                    Err(_) => break,
                };
                if relevant && !send_resync(&mut socket).await { break; }
            },
            _ = interval.tick() => if !send_resync(&mut socket).await { break; },
        }
    }
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(None))).await;
}
async fn send_resync(socket: &mut axum::extract::ws::WebSocket) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(5),
            socket.send(axum::extract::ws::Message::Text(
                "{\"type\":\"resync\"}".into()
            ))
        )
        .await,
        Ok(Ok(()))
    )
}
