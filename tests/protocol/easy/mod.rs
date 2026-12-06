mod commands;
mod paginate;
mod resources;

use crate::{
    gateway::{next_packet, packet},
    support::{discover, read_request, reply},
};
use micup::{
    ClientLog, Error, Logger,
    easy::{Client, ClientOptions, CommandSyncOptions, HandlerErrors},
    gateway::GatewayLifecycle,
    model::{CommandDefinition, CustomStatus, MessageBody, PresenceStatus},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::accept_async;

#[tokio::test]
async fn easy_client_routes_gateway_interactions_and_stops_cleanly() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (responded, callback) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let mut ws = accept_async(listener.accept().await.unwrap().0).await.unwrap();
            packet(&mut ws, json!({"op":10,"d":{"heartbeat_interval":30000}})).await;
            let identify = next_packet(&mut ws).await;
            assert_eq!(identify["d"]["shard"], json!([0, 1]));
            assert_eq!(identify["d"]["presence"], json!({
                "status":"invisible","afk":false,"mobile":false,"custom_status":{"text":"Testing"}
            }));
            packet(&mut ws, json!({"op":0,"t":"READY","s":1,"d":{
                "session_id":"client-test","user":{"id":"11","username":"sample"},
                "guilds":[{"id":"10","name":"Sample Guild","channels":[{"id":"21","type":0}]}]
            }})).await;
            let (http, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/applications/@me http/1.1"));
            reply(http, "200 OK", "", json!({"id":"11","name":"sample"})).await;
            let (http, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/applications/11/guilds/10/commands http/1.1"));
            reply(http, "200 OK", "", json!([])).await;
            let (http, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/applications/11/guilds/10/commands http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["name"], "ping");
            reply(http, "200 OK", "", json!({"id":"19","application_id":"11","name":"ping","type":1})).await;
            packet(&mut ws, json!({"op":0,"t":"FAIL_TEST","s":2,"d":{}})).await;
            for (sequence, kind, data) in [
                (3, 3, json!({"custom_id":"button"})),
                (4, 2, json!({"name":"ping"})),
                (5, 2, json!({"name":"fail"})),
            ] {
                packet(&mut ws, json!({"op":0,"t":"INTERACTION_CREATE","s":sequence,"d":{
                    "id":(20 + sequence).to_string(),"application_id":"11","token":"test","type":kind,"data":data
                }})).await;
            }
            let (http, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/24/test/callback http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"type":4,"data":{"content":"pong","flags":64}}));
            reply(http, "200 OK", "", Value::Null).await;
            let (http, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/25/test/callback http/1.1"));
            assert_eq!(
                serde_json::from_slice::<Value>(&body).unwrap(),
                json!({"type":4,"data":{"content":"Something went wrong while running this command.","flags":64}})
            );
            reply(http, "200 OK", "", Value::Null).await;
            assert_eq!(next_packet(&mut ws).await, json!({"op":3,"d":{
                "status":"invisible","afk":false,"mobile":false,"custom_status":null
            }}));
            responded.send(()).unwrap();
            let _ = futures_util::StreamExt::next(&mut ws).await;
        });

        let logs = Arc::new(Mutex::new(Vec::new()));
        let logged = logs.clone();
        let mut client = Client::connect_to(&format!("http://{addr}"), "test-token", ClientOptions {
            register_on_start: Some(CommandSyncOptions { guild_id: Some("10".into()), ..CommandSyncOptions::default() }),
            logger: Some(Logger::new(move |entry| logged.lock().unwrap().push(entry))),
            handler_errors: HandlerErrors::Report,
            ..ClientOptions::default()
        }).await.unwrap();
        client.define_command(CommandDefinition::slash("ping", "Ping")).unwrap();
        client.events().once_raw("FAIL_TEST", |_| async { Err(Error::Gateway("test handler failed")) });
        let mut lifecycle = client.sessions()[0].lifecycle_events();
        client.set_status(PresenceStatus::Offline).unwrap();
        client.set_custom_status(Some(CustomStatus::text("Testing"))).unwrap();
        assert!(client.set_custom_status(Some(CustomStatus::text("🧪".repeat(65)))).is_err());
        client.command("ping", |mut interaction| async move { interaction.reply(&MessageBody::text("pong"), true).await }).unwrap();
        client.command("fail", |_| async { Err(Error::Gateway("route failed")) }).unwrap();
        let wait = client.await_interaction(|event| event.custom_id() == Some("button"), Some(Duration::from_secs(3)));
        let cancelled = client.await_interaction(|_| false, None);
        assert!(!client.is_ready());
        let check = async {
            client.wait_until_ready(Duration::from_secs(2)).await.unwrap();
            let interaction = wait.await.unwrap();
            assert_eq!(interaction.raw().id, "23");
            assert_eq!(lifecycle.recv().await.unwrap(), GatewayLifecycle::Ready { resumed: false });
            assert!(client.is_ready());
            assert_eq!(client.channel("21").unwrap().id, "21");
            assert_eq!(client.resources().channel("21").unwrap().guild().unwrap().id, "10");
            assert_eq!(client.guild("10").unwrap().name.as_deref(), Some("Sample Guild"));
            assert_eq!(client.guild_count(), 1);
            assert!(client.uptime().is_some());
            client.set_custom_status(None).unwrap();
            callback.await.unwrap();
            client.stop();
            assert!(matches!(cancelled.await, Err(Error::GatewayDisconnected)));
        };
        let (result, ()) = tokio::join!(client.run(), check);
        result.unwrap();
        assert!(!client.is_ready());
        assert!(client.uptime().is_none());
        {
            let entries = logs.lock().unwrap();
            assert!(matches!(entries[0], ClientLog::Gateway { shard_id: 0, lifecycle: GatewayLifecycle::Ready { resumed: false } }));
            assert!(matches!(&entries[1], ClientLog::HandlerFailed { shard_id: 0, event, sequence: Some(2) } if event == "FAIL_TEST"));
        }
        server.await.unwrap();
    }).await.unwrap();
}
