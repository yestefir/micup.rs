use crate::support::{discover, read_request, reply};
use micup::{
    Event,
    easy::{Client, ClientOptions, Shards},
    model::MessageBody,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn resource_handles_send_replies_and_preserve_member_lookup_ids() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/10 http/1.1"));
            reply(socket, "200 OK", "", json!({"id":"10","guild_id":"11","type":0})).await;
            for (message, expected) in [
                ("20", json!({"content":"first"})),
                ("21", json!({"content":"reply","message_reference":{"message_id":"20","channel_id":"10"}})),
            ] {
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);
                reply(socket, "200 OK", "", json!({"id":message,"channel_id":"10","author":{"id":"12","username":"bot"}})).await;
            }
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("delete /api/v1/channels/10/messages/21 http/1.1"));
            assert!(head.contains("x-audit-log-reason: finished%20test\r\n"));
            reply(socket, "204 No Content", "", Value::Null).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/11/members/13 http/1.1"));
            reply(socket, "200 OK", "", json!({"roles":["14"]})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/guilds/11/members/13 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"nick":null}));
            reply(socket, "200 OK", "", json!({"roles":["14"],"nick":null})).await;
        });
        let client = Client::connect_to(&format!("http://{addr}"), "test-token", ClientOptions { shards: Shards::Disabled, ..ClientOptions::default() }).await.unwrap();
        let (seen, mut observed) = tokio::sync::mpsc::channel(1);
        client.on_message(move |message, event| {
            let seen = seen.clone();
            async move { seen.send((message.id.clone(), event.shard_id, message.author().id.clone())).await.unwrap(); Ok(()) }
        });
        client.handle_dispatch(Event { name: "MESSAGE_CREATE".into(), data: json!({"id":"19","channel_id":"10","author":{"id":"12","username":"bot"}}), sequence: Some(3), shard_id: 0 }).await.unwrap();
        assert_eq!(observed.recv().await.unwrap(), ("19".into(), 0, "12".into()));
        let resources = client.resources().clone();
        let channel = resources.fetch_channel("10").await.unwrap();
        assert!(channel.is_text());
        let message = channel.send(&MessageBody::text("first")).await.unwrap();
        assert_eq!(message.author().id, "12");
        let reply = message.reply(MessageBody::text("reply")).await.unwrap();
        reply.delete(Some("Finished test")).await.unwrap();
        let member = resources.fetch_member("11", "13").await.unwrap();
        assert!(member.user().is_none());
        assert!(member.has_role("14"));
        let edited = member.set_nickname(None, None).await.unwrap();
        assert_eq!(edited.user_id(), "13");
        assert_eq!(edited.guild_id(), "11");
        server.await.unwrap();
    }).await.unwrap();
}
