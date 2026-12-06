use crate::support::discover;
use futures_util::{SinkExt, StreamExt};
use micup::{Error, MicupClient, SessionOptions, gateway, model::Message};
use serde_json::{Value, json};
use std::{io::Write, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_async, accept_hdr_async,
    tungstenite::{
        Message as Frame,
        handshake::server::{Request, Response},
        protocol::{CloseFrame, frame::coding::CloseCode},
    },
};
use zstd::stream::{
    raw::{Decoder, Operation},
    write::Encoder,
};

pub(super) async fn packet(socket: &mut WebSocketStream<TcpStream>, value: Value) {
    socket
        .send(Frame::Text(value.to_string().into()))
        .await
        .unwrap();
}

pub(super) async fn next_packet(socket: &mut WebSocketStream<TcpStream>) -> Value {
    let frame = socket.next().await.unwrap().unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
}

fn compress(encoder: &mut Encoder<'_, Vec<u8>>, payload: &str) -> Vec<u8> {
    encoder.write_all(payload.as_bytes()).unwrap();
    encoder.flush().unwrap();
    std::mem::take(encoder.get_mut())
}

async fn receive_compressed(
    socket: &mut WebSocketStream<TcpStream>,
    decoder: &mut Decoder<'_>,
) -> Value {
    let frame = socket.next().await.unwrap().unwrap();
    assert!(frame.is_binary());
    let mut buffer = [0; 16_384];
    let status = decoder
        .run_on_buffers(&frame.into_data(), &mut buffer)
        .unwrap();
    serde_json::from_slice(&buffer[..status.bytes_written]).unwrap()
}

#[tokio::test]
async fn compressed_connection_uses_one_stream_in_each_direction() {
    const CONTENT: &str = "Micup { \"gateway\" } \\ Türkçe";
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway?keep=me&compress=legacy"),
            )
            .await;
            let (socket, _) = listener.accept().await.unwrap();
            let mut socket = accept_hdr_async(socket, |request: &Request, response: Response| {
                assert_eq!(
                    request.uri().query(),
                    Some("keep=me&v=1&encoding=json&compress=zstd-stream&stream=1")
                );
                Ok(response)
            })
            .await
            .unwrap();
            let mut encoder = Encoder::new(Vec::new(), 0).unwrap();
            let mut decoder = Decoder::new().unwrap();
            let hello = compress(&mut encoder, r#"{"op":10,"d":{"heartbeat_interval":500}}"#);
            let (head, tail) = hello.split_at(3);
            socket
                .send(Frame::Binary(head.to_vec().into()))
                .await
                .unwrap();
            socket
                .send(Frame::Binary(tail.to_vec().into()))
                .await
                .unwrap();
            assert_eq!(receive_compressed(&mut socket, &mut decoder).await["op"], 2);
            let ready = r#"{"op":0,"s":1,"t":"READY","d":{"session_id":"compressed-test","user":{"id":"5"},"guilds":[{"id":"10"}]}}"#;
            let message = json!({"op":0,"s":2,"t":"TEST","d":{"text":CONTENT}});
            let dispatches = format!("{ready} \n {message}");
            let frame = compress(&mut encoder, &dispatches);
            socket.send(Frame::Binary(frame.into())).await.unwrap();
            let counts = receive_compressed(&mut socket, &mut decoder).await;
            assert_eq!(counts["op"], 15);
            assert_eq!(counts["d"]["guild_ids"], json!(["10"]));
            assert_eq!(counts["d"]["nonce"].as_str().unwrap().len(), 24);
            let count_response = json!({"op":0,"s":3,"t":"GUILD_COUNTS_UPDATE","d":{
                "nonce":counts["d"]["nonce"],"counts":[{"guild_id":"10","member_count":123,"online_count":42}]
            }});
            let frame = compress(&mut encoder, &count_response.to_string());
            socket.send(Frame::Binary(frame.into())).await.unwrap();

            let members = receive_compressed(&mut socket, &mut decoder).await;
            assert_eq!(members["op"], 8);
            assert_eq!(members["d"]["guild_id"], "10");
            for (sequence, index, user_id) in [(4, 1, "11"), (5, 0, "10")] {
                let chunk = json!({"op":0,"s":sequence,"t":"GUILD_MEMBERS_CHUNK","d":{
                    "nonce":members["d"]["nonce"],"guild_id":"10","chunk_index":index,"chunk_count":2,
                    "members":[{"user":{"id":user_id,"username":"test"}}]
                }});
                let frame = compress(&mut encoder, &chunk.to_string());
                socket.send(Frame::Binary(frame.into())).await.unwrap();
            }
            assert_eq!(
                receive_compressed(&mut socket, &mut decoder).await,
                json!({"op":1,"d":5})
            );
            socket
                .close(Some(CloseFrame {
                    code: CloseCode::from(4004),
                    reason: "".into(),
                }))
                .await
                .unwrap();
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let session = client
            .new_session(SessionOptions {
                compress: true,
                ..SessionOptions::default()
            })
            .unwrap();
        let session_ref = &session;
        let result = session
            .run(|event| async move {
                if event.name == gateway::READY {
                    assert_eq!(session_ref.state().bot_id().as_deref(), Some("5"));
                    assert_eq!(session_ref.state().guild_ids(), ["10"]);
                }
                if event.name == "TEST" {
                    assert_eq!(event.data["text"], CONTENT);
                    let sender = session_ref.sender()?;
                    let counts = sender.request_guild_counts(&["10", "10"]).await?;
                    assert_eq!(counts[0].online_count, 42);
                    let members = sender.request_members("10", &gateway::GuildMembersRequest::default()).await?;
                    let ids: Vec<_> = members.into_iter().map(|member| member.user.unwrap().id).collect();
                    assert_eq!(ids, ["10", "11"]);
                    assert!(matches!(
                        sender.request_members("10", &gateway::GuildMembersRequest::default()).await,
                        Err(Error::GatewayRateLimited { opcode: 8, .. })
                    ));
                }
                Ok(())
            })
            .await;
        assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        assert!(matches!(session.sender(), Err(Error::GatewayDisconnected)));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn resumes_after_handler_failure_and_heartbeats_during_processing() {
    timeout(Duration::from_secs(8), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let heartbeat_seen = Arc::new(Notify::new());
        let server = tokio::spawn({
            let heartbeat_seen = heartbeat_seen.clone();
            async move {
                discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
                let hello = json!({"op": 10, "d": {"heartbeat_interval": 100}});
                let ready = json!({"op": 0, "t": "READY", "s": 1, "d": {"session_id": "test-session"}});
                let message = json!({"op": 0, "t": "MESSAGE_CREATE", "s": 2, "d": {
                    "id": "11", "channel_id": "10", "author": {"id": "12", "username": "test"}, "content": "!ping"
                }});
                let (socket, _) = listener.accept().await.unwrap();
                let mut gateway = accept_async(socket).await.unwrap();
                packet(&mut gateway, hello.clone()).await;
                let identify = next_packet(&mut gateway).await;
                assert_eq!(identify["op"], 2);
                assert_eq!(identify["d"]["token"], "test-token");
                assert_eq!(identify["d"]["shard"], json!([0, 1]));
                packet(&mut gateway, ready).await;
                packet(&mut gateway, message.clone()).await;
                assert_eq!(next_packet(&mut gateway).await, json!({"op": 1, "d": 1}));
                packet(&mut gateway, json!({"op": 11})).await;
                heartbeat_seen.notify_one();

                let (socket, _) = listener.accept().await.unwrap();
                let mut gateway = accept_async(socket).await.unwrap();
                packet(&mut gateway, hello).await;
                let resume = next_packet(&mut gateway).await;
                assert_eq!(resume, json!({"op": 6, "d": {"token": "test-token", "session_id": "test-session", "seq": 1}}));
                packet(&mut gateway, message).await;
                packet(&mut gateway, json!({"op":0,"s":3,"t":"RESUMED","d":{}})).await;
                assert_eq!(next_packet(&mut gateway).await, json!({"op": 1, "d": 3}));
                packet(&mut gateway, json!({"op":11})).await;
                packet(&mut gateway, json!({"op":0,"s":4,"t":"HEARTBEAT_OBSERVED","d":{}})).await;
                assert_eq!(next_packet(&mut gateway).await, json!({"op": 1, "d": 4}));
                gateway.close(Some(CloseFrame {code: CloseCode::from(4004), reason: "test shutdown".into()})).await.unwrap();
            }
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let session = client.new_session(SessionOptions {
            reconnect: gateway::ReconnectPolicy { initial: Duration::from_millis(25), maximum: Duration::from_millis(100) },
            ..SessionOptions::default()
        }).unwrap();
        let mut lifecycle = session.lifecycle_events();
        let mut received = 0;
        let session_ref = &session;
        let result = session.run(|event| {
            if event.name == gateway::MESSAGE_CREATE {
                received += 1;
            }
            let received = received;
            let heartbeat_seen = heartbeat_seen.clone();
            async move {
                if event.name == "HEARTBEAT_OBSERVED" {
                    assert!(session_ref.latency().is_some_and(|time| time < Duration::from_secs(1)));
                }
                if event.name == gateway::MESSAGE_CREATE {
                    let message: Message = event.decode()?;
                    assert_eq!(message.content, "!ping");
                    if received == 1 {
                        heartbeat_seen.notified().await;
                        return Err(Error::Gateway("simulate handler failure"));
                    }
                }
                Ok(())
            }
        }).await;
        assert!(matches!(
            result,
            Err(Error::GatewayClosedWithReason { code: 4004, reason }) if reason == "test shutdown"
        ));
        assert_eq!(received, 2);
        assert!(session.latency().is_none());
        assert_eq!(lifecycle.try_recv().unwrap(), gateway::GatewayLifecycle::Ready { resumed: false });
        assert_eq!(lifecycle.try_recv().unwrap(), gateway::GatewayLifecycle::Disconnected { close_code: None, retry_in: Some(Duration::from_millis(25)) });
        assert_eq!(lifecycle.try_recv().unwrap(), gateway::GatewayLifecycle::Ready { resumed: true });
        assert_eq!(lifecycle.try_recv().unwrap(), gateway::GatewayLifecycle::Disconnected { close_code: Some(4004), retry_in: None });
        server.await.unwrap();
    }).await.unwrap();
}
