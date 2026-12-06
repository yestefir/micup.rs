use crate::{
    gateway::{next_packet, packet},
    support::{discover, read_request, reply},
};
use micup::{Error, MicupClient, SessionOptions};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    net::TcpListener,
    sync::Notify,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    accept_async,
    tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

fn member(id: u32, bot: bool) -> Value {
    json!({"user":{"id":id.to_string(),"username":"sample","bot":bot}})
}

#[tokio::test]
async fn merges_gateway_changes_over_paginated_member_inventory() {
    timeout(Duration::from_secs(7), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let observed = Arc::new(Notify::new());
        let verified = Arc::new(Notify::new());
        let server_observed = observed.clone();
        let server_verified = verified.clone();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let mut socket = accept_async(listener.accept().await.unwrap().0).await.unwrap();
            packet(&mut socket, json!({"op":10,"d":{"heartbeat_interval":30000}})).await;
            assert_eq!(next_packet(&mut socket).await["op"], 2);
            packet(&mut socket, json!({"op":0,"s":1,"t":"READY","d":{
                "session_id":"inventory", "user":{"id":"5"}, "guilds":[
                    {"id":"10","members":[member(1,false)],"voice_states":[{"member":member(2,true)}]},
                    {"id":"20","unavailable":true}
                ]
            }})).await;

            let (first, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10/members?limit=1000 http/1.1"));
            assert!(head.contains("authorization: bot test-token\r\n"));
            let page: Vec<_> = (1..=1000).map(|id| member(id, false)).collect();
            reply(first, "200 OK", "", json!(page)).await;
            let (second, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10/members?after=1000&limit=1000 http/1.1"));

            packet(&mut socket, json!({"op":0,"s":2,"t":"GUILD_MEMBER_REMOVE","d":{
                "guild_id":"10","user":{"id":"1"}
            }})).await;
            packet(&mut socket, json!({"op":0,"s":3,"t":"GUILD_MEMBER_ADD","d":{
                "guild_id":"10","user":{"id":"1002","username":"joined","bot":true}
            }})).await;
            packet(&mut socket, json!({"op":0,"s":4,"t":"VOICE_STATE_UPDATE","d":{
                "guild_id":"10","channel_id":"12","user_id":"2","member":member(2,true)
            }})).await;
            server_observed.notified().await;
            reply(second, "200 OK", "", json!([member(1001,true)])).await;
            server_verified.notified().await;
            packet(&mut socket, json!({"op":0,"s":5,"t":"GUILD_DELETE","d":{
                "id":"10","unavailable":true
            }})).await;
            packet(&mut socket, json!({"op":0,"s":6,"t":"GUILD_DELETE","d":{"id":"20"}})).await;
            server_observed.notified().await;
            socket.close(Some(CloseFrame { code: CloseCode::from(4004), reason: "".into() })).await.unwrap();
        });

        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let manager = client.new_shard_manager(1, SessionOptions { track_members: true, ..SessionOptions::default() }).unwrap();
        let run = manager.run(|event| {
            let observed = &observed;
            let manager = &manager;
            async move {
                if event.name == "READY" {
                    let snapshots = manager.member_inventories();
                    assert_eq!(snapshots[0].members.len(), 2);
                    assert!(!snapshots[0].complete);
                    assert!(!snapshots[1].available);
                }
                if event.sequence == Some(4) || event.sequence == Some(6) {
                    observed.notify_one();
                }
                Ok(())
            }
        });
        let verify = async {
            loop {
                let snapshots = manager.member_inventories();
                if snapshots.first().is_some_and(|entry| entry.complete) {
                    let complete = &snapshots[0];
                    assert!(complete.available);
                    assert_eq!(complete.guild_id, "10");
                    assert_eq!(complete.members.len(), 1001);
                    assert!(!complete.members.contains_key("1"));
                    assert_eq!(complete.members.get("2"), Some(&true));
                    assert_eq!(complete.members.get("1001"), Some(&true));
                    assert_eq!(complete.members.get("1002"), Some(&true));
                    verified.notify_one();
                    break;
                }
                sleep(Duration::from_millis(10)).await;
            }
        };
        let (result, ()) = tokio::join!(run, verify);
        assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        let snapshots = manager.member_inventories();
        assert_eq!(snapshots.len(), 1);
        assert!(snapshots[0].complete);
        assert!(!snapshots[0].available);
        server.await.unwrap();
    }).await.unwrap();
}
