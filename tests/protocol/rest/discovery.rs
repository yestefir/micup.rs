use crate::support::{read_request, reply};
use micup::{Error, MicupClient};
use serde_json::json;
use tokio::net::TcpListener;

#[tokio::test]
async fn rejects_discovery_documents_over_64_kibibytes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (socket, head, _) = read_request(&listener).await;
        assert!(head.starts_with("get /.well-known/fluxer http/1.1"));
        reply(
            socket,
            "200 OK",
            "",
            json!({"padding":"x".repeat(64 * 1024 + 1)}),
        )
        .await;
    });
    let result = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await;
    assert!(matches!(result, Err(Error::ResponseTooLarge)));
    server.await.unwrap();
}
