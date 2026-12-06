use crate::support::{read_request, reply};
use micup::{
    BotInviteOptions, MicupClient,
    model::{ImageFormat, ImageOptions, Permissions},
};
use serde_json::json;
use std::{collections::HashMap, num::NonZeroU32, time::Duration};
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn caches_bot_identity_and_builds_invite_and_media_urls() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (socket, _, _) = read_request(&listener).await;
            reply(
                socket,
                "200 OK",
                "",
                json!({"endpoints": {
                    "api_public": format!("http://{addr}/api"),
                    "gateway": format!("ws://{addr}/gateway"),
                    "media": "https://cdn.example.test/images/",
                    "invite": "https://micup.example.test/invite/"
                }}),
            )
            .await;

            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/users/@me http/1.1"));
            assert!(head.contains("authorization: bot mtiz.shared\r\n"));
            reply(
                socket,
                "200 OK",
                "",
                json!({
                    "id": "123", "username": "ada", "bot": true, "avatar": "a_blue/red"
                }),
            )
            .await;

            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/oauth2/applications/123/public http/1.1"));
            assert!(!head.contains("authorization:"));
            reply(
                socket,
                "200 OK",
                "",
                json!({"id":"123","name":"Ada","bot_public":true}),
            )
            .await;
        });

        let client = MicupClient::connect_to(&format!("http://{addr}"), "MTIz.shared")
            .await
            .unwrap();
        assert_eq!(client.token_id().as_deref(), Some("123"));
        let clone = client.clone();
        let (user, cached) = tokio::try_join!(client.bot_user(), clone.bot_user()).unwrap();
        assert!(std::ptr::eq(user, cached));
        let oauth = client
            .bot_invite_url(BotInviteOptions {
                scopes: &["bot", "applications.commands"],
                permissions: Some(Permissions::CONNECT),
                guild_id: Some("10"),
            })
            .await
            .unwrap();
        assert_eq!(oauth.path(), "/oauth2/authorize");
        assert_eq!(
            oauth.query_pairs().collect::<HashMap<_, _>>(),
            HashMap::from([
                ("client_id".into(), "123".into()),
                ("scope".into(), "bot applications.commands".into()),
                ("permissions".into(), "1048576".into()),
                ("guild_id".into(), "10".into()),
            ])
        );
        let avatar = client
            .media()
            .unwrap()
            .user_avatar(
                user,
                ImageOptions {
                    format: ImageFormat::Png,
                    size: NonZeroU32::new(128),
                },
            )
            .unwrap();
        assert_eq!(
            avatar.as_str(),
            "https://cdn.example.test/images/avatars/123/a_blue%2Fred.png?animated=false&size=128"
        );
        assert_eq!(
            client.invite_url("abc/def").unwrap().path(),
            "/invite/abc%2Fdef"
        );
        assert!(
            client
                .rest
                .public_application("123")
                .await
                .unwrap()
                .bot_public
        );
        server.await.unwrap();
    })
    .await
    .unwrap();
}
