use crate::{
    gateway::{next_packet, packet},
    support::discover,
};
use micup::{
    Error, MicupClient, SessionOptions,
    gateway::{
        BeforeIdentify, GatewayLifecycle, OP_HEARTBEAT, OP_IDENTIFY, OP_REQUEST_FORUM_UNREADS,
        OP_REQUEST_GUILD_COUNTS,
    },
    model::PresenceStatus,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::{Instant, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, accept_async,
    tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

async fn next_command(socket: &mut WebSocketStream<TcpStream>) -> Value {
    loop {
        let message = next_packet(socket).await;
        if message["op"] != OP_HEARTBEAT {
            return message;
        }
        packet(socket, json!({"op":11})).await;
    }
}

struct HandlerDropped<'a>(&'a AtomicBool);

impl Drop for HandlerDropped<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[tokio::test]
async fn invalidation_reidentifies_with_heartbeats_on_the_same_socket() {
    timeout(Duration::from_secs(12), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handler_started = Notify::new();
        let checked_second_ready = Notify::new();
        let hook_released = Arc::new(Notify::new());
        let identify_calls = Arc::new(AtomicUsize::new(0));
        let dropped = AtomicBool::new(false);
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(&mut socket, json!({"op":10,"d":{"heartbeat_interval":250}})).await;
            let identify = next_command(&mut socket).await;
            let identified_at = Instant::now();
            assert_eq!(identify["op"], OP_IDENTIFY);
            packet(
                &mut socket,
                json!({"op":0,"t":"READY","s":1,"d":{
                    "session_id":"original","user":{"id":"5"},"guilds":[{"id":"10"}]
                }}),
            )
            .await;
            packet(
                &mut socket,
                json!({"op":12,"d":{
                    "code":"EXAMPLE_REFUSAL","message":"request refused","details":{"ordinal":1}
                }}),
            )
            .await;
            let counts = next_command(&mut socket).await;
            assert_eq!(counts["op"], OP_REQUEST_GUILD_COUNTS);
            packet(
                &mut socket,
                json!({"op":0,"t":"PENDING_HANDLER","s":2,"d":{}}),
            )
            .await;
            handler_started.notified().await;
            packet(&mut socket, json!({"op":9,"d":false})).await;
            packet(&mut socket, json!({"op":12,"d":{"details":{"ordinal":2}}})).await;

            loop {
                let heartbeat = next_packet(&mut socket).await;
                assert_eq!(heartbeat["op"], OP_HEARTBEAT);
                packet(&mut socket, json!({"op":11})).await;
                if heartbeat["d"].is_null() {
                    hook_released.notify_one();
                    break;
                }
            }
            let identify_again = next_command(&mut socket).await;
            assert!(identified_at.elapsed() >= Duration::from_secs(4));
            assert_eq!(identify_again["op"], OP_IDENTIFY);
            assert_eq!(identify_again["d"]["token"], "test-token");
            assert_eq!(identify_again["d"]["presence"]["status"], "idle");
            assert_eq!(
                identify_again["d"]["ignored_events"],
                json!(["TYPING_START"])
            );
            packet(
                &mut socket,
                json!({"op":0,"t":"READY","s":1,"d":{
                    "session_id":"replacement","user":{"id":"5"},"guilds":[{"id":"20"}]
                }}),
            )
            .await;
            checked_second_ready.notified().await;
            packet(&mut socket, json!({"op":7})).await;
        };

        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let session = client
                .new_session(SessionOptions {
                    ignored_events: vec!["TYPING_START".into()],
                    before_identify: Some(BeforeIdentify::new({
                        let hook_released = hook_released.clone();
                        let identify_calls = identify_calls.clone();
                        move |shard| {
                            let hook_released = hook_released.clone();
                            let identify_calls = identify_calls.clone();
                            async move {
                                assert_eq!((shard.id, shard.count), (0, 1));
                                if identify_calls.fetch_add(1, Ordering::Relaxed) == 1 {
                                    hook_released.notified().await;
                                }
                                Ok(())
                            }
                        }
                    })),
                    ..SessionOptions::default()
                })
                .unwrap();
            let mut lifecycle = session.lifecycle_events();
            let mut errors = session.gateway_errors();
            let run = session.run_once(|event| {
                let dropped = &dropped;
                let handler_started = &handler_started;
                async move {
                    if event.name == "PENDING_HANDLER" {
                        let _dropped = HandlerDropped(dropped);
                        handler_started.notify_one();
                        std::future::pending::<()>().await;
                    }
                    Ok(())
                }
            });
            let verify = async {
                assert_eq!(
                    lifecycle.recv().await.unwrap(),
                    GatewayLifecycle::Ready { resumed: false }
                );
                let refusal = errors.recv().await.unwrap();
                assert_eq!(refusal.shard_id, 0);
                assert_eq!(refusal.code(), Some("EXAMPLE_REFUSAL"));
                assert_eq!(refusal.message(), Some("request refused"));
                assert_eq!(refusal.data["details"]["ordinal"], 1);
                let old = session.sender().unwrap();
                assert_eq!(old.session_id(), Some("original"));
                assert_eq!(session.state().guild_ids(), ["10"]);
                assert!(matches!(
                    old.request_guild_counts(&["10"]).await,
                    Err(Error::GatewayDisconnected)
                ));
                assert_eq!(
                    lifecycle.recv().await.unwrap(),
                    GatewayLifecycle::SessionReset
                );
                assert!(dropped.load(Ordering::Relaxed));
                assert!(!session.is_ready());
                assert!(session.state().guild_ids().is_empty());
                assert!(matches!(session.sender(), Err(Error::GatewayDisconnected)));
                assert!(matches!(
                    old.send(OP_REQUEST_FORUM_UNREADS, json!({})).await,
                    Err(Error::GatewayDisconnected)
                ));
                session.set_status(PresenceStatus::Idle).unwrap();
                let error_during_identify = errors.recv().await.unwrap();
                assert!(error_during_identify.code().is_none());
                assert_eq!(error_during_identify.data["details"]["ordinal"], 2);
                assert_eq!(
                    lifecycle.recv().await.unwrap(),
                    GatewayLifecycle::Ready { resumed: false }
                );
                assert_eq!(session.session_id().as_deref(), Some("replacement"));
                assert_eq!(session.state().guild_ids(), ["20"]);
                assert!(old.session_id().is_none());
                checked_second_ready.notify_one();
                assert_eq!(
                    lifecycle.recv().await.unwrap(),
                    GatewayLifecycle::Disconnected {
                        close_code: None,
                        retry_in: None,
                    }
                );
            };
            let (result, ()) = tokio::join!(run, verify);
            assert!(matches!(result, Err(Error::GatewayReconnectRequested)));
            assert_eq!(identify_calls.load(Ordering::Relaxed), 2);
        };
        tokio::join!(client, server);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn client_gateway_returns_a_retryable_close() {
    timeout(Duration::from_secs(4), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let result = client
                .gateway(SessionOptions::default(), |_| async { Ok(()) })
                .await;
            assert!(matches!(
                result,
                Err(Error::GatewayClosedWithReason { code: 4000, reason }) if reason == "maintenance"
            ));
        };
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(
                &mut socket,
                json!({"op":10,"d":{"heartbeat_interval":30000}}),
            )
            .await;
            assert_eq!(next_packet(&mut socket).await["op"], OP_IDENTIFY);
            socket
                .close(Some(CloseFrame {
                    code: CloseCode::from(4000),
                    reason: "maintenance".into(),
                }))
                .await
                .unwrap();
        };
        tokio::join!(client, server);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn repeated_run_once_resumes_the_same_session() {
    timeout(Duration::from_secs(4), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let hello = json!({"op":10,"d":{"heartbeat_interval":30000}});
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(&mut socket, hello.clone()).await;
            assert_eq!(next_packet(&mut socket).await["op"], OP_IDENTIFY);
            packet(
                &mut socket,
                json!({"op":0,"t":"READY","s":42,"d":{
                    "session_id":"keep-cursor","user":{"id":"5"},"guilds":[{"id":"15"}]
                }}),
            )
            .await;
            // Request a heartbeat after the write from the READY handler. Its cursor
            // confirms the handler has completed before this connection closes.
            assert_eq!(
                next_packet(&mut socket).await["op"],
                OP_REQUEST_FORUM_UNREADS
            );
            loop {
                packet(&mut socket, json!({"op":1})).await;
                let heartbeat = next_packet(&mut socket).await;
                assert_eq!(heartbeat["op"], OP_HEARTBEAT);
                packet(&mut socket, json!({"op":11})).await;
                if heartbeat["d"] == 42 {
                    break;
                }
            }
            packet(&mut socket, json!({"op":7})).await;

            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(&mut socket, hello).await;
            assert_eq!(
                next_packet(&mut socket).await,
                json!({"op":6,"d":{
                    "token":"test-token", "session_id":"keep-cursor", "seq":42
                }})
            );
            packet(&mut socket, json!({"op":0,"t":"RESUMED","s":43,"d":{}})).await;
            assert_eq!(
                next_packet(&mut socket).await["op"],
                OP_REQUEST_FORUM_UNREADS
            );
            packet(&mut socket, json!({"op":7})).await;
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let identifies = Arc::new(AtomicUsize::new(0));
            let session = client
                .new_session(SessionOptions {
                    before_identify: Some(BeforeIdentify::new({
                        let identifies = identifies.clone();
                        move |_| {
                            identifies.fetch_add(1, Ordering::Relaxed);
                            std::future::ready(Ok(()))
                        }
                    })),
                    ..SessionOptions::default()
                })
                .unwrap();
            let session_ref = &session;
            for name in ["READY", "RESUMED"] {
                let result = session
                    .run_once(|event| async move {
                        assert_eq!(event.name, name);
                        assert_eq!(session_ref.state().guild_ids(), ["15"]);
                        session_ref.send(OP_REQUEST_FORUM_UNREADS, json!({})).await
                    })
                    .await;
                assert!(matches!(result, Err(Error::GatewayReconnectRequested)));
                assert!(!session.is_ready());
            }
            assert_eq!(identifies.load(Ordering::Relaxed), 1);
        };
        tokio::join!(client, server);
    })
    .await
    .unwrap();
}
