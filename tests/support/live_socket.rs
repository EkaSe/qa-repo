use futures_util::StreamExt;
use tokio::{
    net::TcpStream,
    time::{Duration, timeout},
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::client::IntoClientRequest};
pub type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub async fn connect(url: &str, origin: &str, token: &str) -> Socket {
    let mut request = format!("{}/events", url.replacen("http:", "ws:", 1))
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", origin.parse().unwrap());
    request.headers_mut().insert(
        "sec-websocket-protocol",
        format!("qar-live, {token}").parse().unwrap(),
    );
    let (mut socket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
    assert_eq!(response.headers()["sec-websocket-protocol"], "qar-live");
    hint(&mut socket).await;
    // Drain listener startup hints before testing a subsequent committed write.
    drain(&mut socket).await;
    socket
}
pub async fn drain(socket: &mut Socket) {
    while let Ok(Some(_)) = timeout(Duration::from_millis(100), socket.next()).await {}
}
pub async fn rejected(url: &str, origin: &str, token: &str) -> u16 {
    let mut request = format!("{}/events", url.replacen("http:", "ws:", 1))
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", origin.parse().unwrap());
    request.headers_mut().insert(
        "sec-websocket-protocol",
        format!("qar-live, {token}").parse().unwrap(),
    );
    match tokio_tungstenite::connect_async(request).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => response.status().as_u16(),
        _ => panic!("Invalid WebSocket subscription was accepted"),
    }
}
pub async fn hint(socket: &mut Socket) {
    let frame = timeout(Duration::from_secs(5), socket.next())
        .await
        .expect("Missing live notification")
        .unwrap()
        .unwrap();
    let body: serde_json::Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
    assert_eq!(body, serde_json::json!({"type":"resync"}));
}
