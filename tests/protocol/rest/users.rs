use crate::support::{read_request, reply};
use micup::{MicupUserSession, UserProfileEdit, model::Patch};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn user_profile_uses_raw_token_and_can_clear_nullable_fields() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /.well-known/fluxer http/1.1"));
            assert!(!head.contains("authorization:"));
            reply(
                socket,
                "200 OK",
                "",
                json!({"endpoints":{"api_public":format!("http://{addr}/api")}}),
            )
            .await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/users/@me http/1.1"));
            assert!(head.contains("authorization: user-token\r\n"));
            reply(
                socket,
                "200 OK",
                "",
                json!({"id":"12","username":"ada","bio":"previous"}),
            )
            .await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/users/@me http/1.1"));
            assert!(head.contains("authorization: user-token\r\n"));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"bio":null,"global_name":"Ada"})
            );
            reply(
                socket,
                "200 OK",
                "",
                json!({"id":"12","username":"ada","bio":null,"global_name":"Ada"}),
            )
            .await;
        });
        let mut user = MicupUserSession::connect_to(&format!("http://{addr}"), "user-token")
            .await
            .unwrap();
        assert_eq!(user.user().bio.as_deref(), Some("previous"));
        user.edit_current_user(&UserProfileEdit {
            bio: Patch::Clear,
            global_name: Patch::Set("Ada".into()),
            ..UserProfileEdit::default()
        })
        .await
        .unwrap();
        assert!(user.user().bio.is_none());
        assert_eq!(user.user().global_name.as_deref(), Some("Ada"));
        server.await.unwrap();
    })
    .await
    .unwrap();
}
