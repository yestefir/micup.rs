use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::Patch,
    rest::{DiscoveryApplicationInput, StickerEdit, StickerInput},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn applies_discovery_and_preserves_explicit_sticker_clears() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/guilds/10/discovery http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
                "description":"Türkçe oyun topluluğu","category_type":1,"primary_language":"tr","custom_tags":["Oyun & Sohbet"]
            }));
            reply(socket, "200 OK", "", json!({
                "guild_id":"10","status":"pending","description":"Türkçe oyun topluluğu","category_type":1,
                "primary_language":"tr","custom_tags":["Oyun & Sohbet"],"applied_at":"2026-12-06T00:00:00Z"
            })).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/guilds/10/stickers/bulk http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
                "stickers":[{"name":"Ada","image":"data:image/png;base64,AA==","description":null}]
            }));
            reply(socket, "200 OK", "", json!({"success":[{"id":"12","name":"Ada"}],"failed":[{"index":0,"error":"duplicate"}]})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/guilds/10/stickers/12 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"name":"Ada","description":null,"tags":[]}));
            reply(socket, "200 OK", "", json!({"id":"12","name":"Ada","description":null,"tags":[]})).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let mut input = DiscoveryApplicationInput { description: "Türkçe oyun topluluğu".into(), category_type: 1,
            primary_language: Some("tr".into()), custom_tags: Some(vec!["#invalid".into()]) };
        assert!(matches!(client.rest.apply_guild_discovery("10", &input).await, Err(Error::Configuration(_))));
        input.custom_tags = Some(vec!["Oyun & Sohbet".into()]);
        assert_eq!(client.rest.apply_guild_discovery("10", &input).await.unwrap().status, "pending");
        let stickers = [StickerInput { name: "Ada", image: "data:image/png;base64,AA==", description: Patch::Clear, tags: None }];
        let created = client.rest.create_stickers("10", &stickers, None).await.unwrap();
        assert_eq!(created.failed[0].index, Some(0));
        let edited = client.rest.edit_sticker("10", &created.success[0].id, &StickerEdit { name: "Ada", description: None, tags: &[] }, None).await.unwrap();
        assert_eq!(edited.tags, Some(vec![]));
        server.await.unwrap();
    }).await.unwrap();
}
