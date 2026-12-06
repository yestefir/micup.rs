use crate::support::{discover, read_request, reply};
use micup::{Error, MicupClient, ShardManagerOptions};
use serde_json::json;
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn resolves_guild_channels_on_the_owning_shard_and_checks_rest_identity() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let manager = client.new_shard_manager_with_options(ShardManagerOptions {
                shard_count: 3,
                shard_ids: Some(vec![2, 0]),
                ..ShardManagerOptions::default()
            }).unwrap();
            let first = manager.session(0).unwrap();
            let owner = manager.session(2).unwrap();

            // An existing partial Gateway record can be supplemented with its guild.
            owner.state().remember_channel(&json!({"id":"100","name":"gateway name"}));
            assert_eq!(manager.resolve_guild("100").await.unwrap().as_deref(), Some("8388608"));
            assert!(first.state().channel("100").is_none());
            let cached = owner.state().channel("100").unwrap();
            assert_eq!(cached.name.as_deref(), Some("gateway name"));
            assert_eq!(cached.topic.as_deref(), Some("rest topic"));
            assert_eq!(owner.resolve_guild("100").await.unwrap().as_deref(), Some("8388608"));

            assert_eq!(first.resolve_guild("101").await.unwrap(), None);
            assert!(matches!(manager.resolve_guild("102").await, Err(Error::Gateway(_))));
            assert!(owner.state().channel("102").is_none());
            assert_eq!(manager.resolve_guild("104").await.unwrap().as_deref(), Some("4194304"));
            assert!(first.state().channel("104").is_none());
            assert!(owner.state().channel("104").is_none());
            assert_eq!(manager.resolve_guild("100").await.unwrap().as_deref(), Some("8388608"));
        };
        let server = async {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let responses = [
                (100, json!({"id":"100","type":0,"guild_id":"8388608","name":"rest name","topic":"rest topic"})),
                (101, json!({"id":"101","type":1})),
                (102, json!({"id":"103","type":0,"guild_id":"4194304"})),
                (104, json!({"id":"104","type":0,"guild_id":"4194304"})),
            ];
            for (id, body) in responses {
                let (socket, head, _) = read_request(&listener).await;
                assert!(head.starts_with(&format!("get /api/v1/channels/{id} http/1.1")));
                reply(socket, "200 OK", "", body).await;
            }
        };
        tokio::join!(client, server);
    }).await.unwrap();
}
