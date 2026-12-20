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
    Path(run): Path<Uuid>,
    query: Result<axum::extract::Query<UpdateQuery>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Updates>, ApiError> {
    let index = query.map_err(|_| invalid())?.0.document;
    let path = ui.path.clone();
    let state = blocking(move || {
        let manifest = crate::directory::view_manifest(&path, Some(run)).map_err(portable_error)?;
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
    .await?;
    Ok(Json(state))
}

pub(super) async fn events(
    State(ui): State<Ui>,
    Path(run): Path<Uuid>,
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
    ui.header(run).await?;
    Ok(socket
        .protocols(["qar-live"])
        .write_buffer_size(1024)
        .max_write_buffer_size(4096)
        .max_frame_size(512)
        .max_message_size(512)
        .on_upgrade(move |socket| live_socket(socket, receiver, stopped, permit)))
}
async fn live_socket(
    mut socket: axum::extract::ws::WebSocket,
    mut receiver: tokio::sync::broadcast::Receiver<()>,
    mut stopped: tokio::sync::watch::Receiver<bool>,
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
                if matches!(signal, Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_))) && !send_resync(&mut socket).await { break; }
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
