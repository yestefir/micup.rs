use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::MessageBody,
    rest::{WebhookEdit, WebhookExecuteOptions},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn webhook_execution_keeps_credentials_and_thread_options_separate() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/webhooks/42 http/1.1"));
            assert!(head.contains("authorization: bot test-token\r\n"));
            reply(socket, "200 OK", "", json!({"id":"42","channel_id":"10","type":1,"name":"hook","token":"path/token?"})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/webhooks/42/path%2ftoken%3f?thread_id=11&wait=true http/1.1"));
            assert!(!head.contains("authorization:"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"content":"Merhaba","username":"Ada"}));
            reply(socket, "200 OK", "", json!({
                "id":"12","channel_id":"11","author":{"id":"42","username":"Ada"},"content":"Merhaba"
            })).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("delete /api/v1/webhooks/42/path%2ftoken%3f/messages/12?thread_id=11 http/1.1"));
            assert!(!head.contains("authorization:"));
            reply(socket, "200 OK", "", Value::Null).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let webhook = client.rest.get_webhook("42", None).await.unwrap();
        assert!(!format!("{webhook:?}").contains("path/token?"));
        let token = webhook.token.as_deref().unwrap();
        let move_hook = WebhookEdit { channel_id: Some("11".into()), ..WebhookEdit::default() };
        assert!(matches!(client.rest.edit_webhook(&webhook.id, Some(token), &move_hook, None).await, Err(Error::Configuration(_))));
        let message = client.rest.execute_webhook(&webhook.id, token, &MessageBody::text("Merhaba"), &[],
            WebhookExecuteOptions { wait: true, thread_id: Some("11"), username: Some("Ada"), ..WebhookExecuteOptions::default() }).await.unwrap().unwrap();
        client.rest.delete_webhook_message(&webhook.id, token, &message.id, Some("11")).await.unwrap();
        server.await.unwrap();
    }).await.unwrap();
}
