use crate::{
    gateway::{next_packet, packet},
    support::{discover, read_request, reply},
};
use micup::{
    Error, MicupClient, ShardManagerOptions,
    gateway::{VoiceEvent, VoiceJoinOptions},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{net::TcpListener, sync::Notify, time::timeout};
use tokio_tungstenite::{
    accept_async,
    tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

#[tokio::test]
async fn joins_voice_with_fast_refusal_and_rejects_stale_leave_after_rotation() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let finished = Arc::new(Notify::new());
        let server = tokio::spawn({
            let finished = finished.clone();
            async move {
                discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
                let (socket, _) = listener.accept().await.unwrap();
                let mut ws = accept_async(socket).await.unwrap();
                packet(&mut ws, json!({"op":10,"d":{"heartbeat_interval":4000}})).await;
                let identify = next_packet(&mut ws).await;
                assert_eq!(identify["op"], 2);
                assert_eq!(identify["d"]["shard"], json!([0, 4]));
                packet(&mut ws, json!({"op":0,"t":"READY","s":1,"d":{
                    "session_id":"voice-session","user":{"id":"5"},
                    "guilds":[{"id":"10","roles":[{"id":"10","permissions":1024}],
                        "channels":[{"id":"91","type":2}],
                        "members":[{"user":{"id":"5","username":"bot"},"roles":[]}]}]
                }})).await;
                let first_join = next_packet(&mut ws).await;
                assert_eq!(first_join, json!({"op":4,"d":{
                    "guild_id":"10","channel_id":"90","self_mute":false,"self_deaf":true,
                    "self_video":false,"self_stream":false
                }}));
                packet(&mut ws, json!({"op":12,"d":{"code":"VOICE_CHANNEL_FULL"}})).await;
                let second_join = next_packet(&mut ws).await;
                assert_eq!(second_join, first_join);
                packet(&mut ws, json!({"op":0,"t":"VOICE_SERVER_UPDATE","s":3,"d":{
                    "guild_id":"10","connection_id":"wrong-channel","endpoint":"voice.example",
                    "token":"secret-wrong-channel","channel_id":"91"
                }})).await;
                let third_join = next_packet(&mut ws).await;
                assert_eq!(third_join, first_join);
                packet(&mut ws, json!({"op":0,"t":"VOICE_SERVER_UPDATE","s":2,"d":{
                    "guild_id":"10","connection_id":"first","endpoint":"voice.example","token":"secret-first"
                }})).await;
                let update = next_packet(&mut ws).await;
                assert_eq!(update["d"]["connection_id"], "first");
                assert_eq!(update["d"]["self_mute"], true);
                packet(&mut ws, json!({"op":0,"t":"VOICE_SERVER_UPDATE","s":4,"d":{
                    "guild_id":"10","connection_id":"second","endpoint":"voice.example","token":"secret-second","channel_id":"90"
                }})).await;
                let (request, headers, body) = read_request(&listener).await;
                assert!(headers.starts_with("post /api/v1/channels/90/soundboard-sounds/35/play http/1.1"));
                assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"session_id":"voice-session","connection_id":"second"}));
                reply(request, "200 OK", "", Value::Null).await;
                let left = next_packet(&mut ws).await;
                assert_eq!(left, json!({"op":4,"d":{"guild_id":"10","channel_id":null,"connection_id":"second"}}));
                finished.notified().await;
                ws.close(Some(CloseFrame { code: CloseCode::from(4004), reason: "".into() })).await.unwrap();
            }
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test").await.unwrap();
        let manager = client.new_shard_manager_with_options(ShardManagerOptions {
            shard_count: 4,
            shard_ids: Some(vec![0]),
            ..ShardManagerOptions::default()
        }).unwrap();
        let manager = &manager;
        let session = manager.session(0).unwrap();
        let rest = &client.rest;
        let result = manager.run(|event| {
            let finished = finished.clone();
            async move {
                if event.name == "READY" {
                    assert_eq!(session.session_id().as_deref(), Some("voice-session"));
                    let options = VoiceJoinOptions { self_deaf: true, self_mute: false };
                    assert!(matches!(manager.join_voice("10", "91", options).await, Err(Error::VoicePermission)));
                    assert!(matches!(manager.join_voice("10", "90", options).await,
                        Err(Error::VoiceRefused { code, .. }) if code == "VOICE_CHANNEL_FULL"));
                    assert!(matches!(manager.join_voice("10", "90", options).await,
                        Err(Error::VoiceMoved { requested, granted }) if requested == "90" && granted == "91"));
                    let grant = manager.join_voice("10", "90", options).await?;
                    assert_eq!(grant.channel_id, "90");
                    assert!(!format!("{grant:?}").contains("secret-first"));
                    let mut notices = session.voice_events();
                    manager.update_voice_state("10", VoiceJoinOptions { self_mute: true, ..options }).await?;
                    let VoiceEvent::GrantRotated { grant, previous_connection_id } = notices.recv().await.unwrap() else {
                        panic!("expected a replacement grant")
                    };
                    assert_eq!(previous_connection_id, "first");
                    assert_eq!(grant.connection_id, "second");
                    manager.leave_voice("10", "first").await?;
                    assert_eq!(manager.voice_grant("10")?.unwrap().connection_id, "second");
                    rest.play_soundboard_in_voice(&session.sender()?, "10", "35").await?;
                    manager.leave_voice("10", "second").await?;
                    assert!(manager.voice_grant("10")?.is_none());
                    finished.notify_one();
                }
                Ok(())
            }
        }).await;
        assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        assert!(!session.is_ready());
        server.await.unwrap();
    }).await.unwrap();
}
