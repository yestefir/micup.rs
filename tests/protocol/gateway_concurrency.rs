use crate::{
    gateway::{next_packet, packet},
    support::discover,
};
use micup::{
    Error, MicupClient, SessionOptions,
    gateway::{DispatchMode, ReconnectPolicy},
};
use serde_json::json;
use std::{
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{net::TcpListener, sync::Notify, time::timeout};
use tokio_tungstenite::{
    accept_async,
    tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

struct Cancellation(Arc<AtomicBool>);

impl Drop for Cancellation {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[tokio::test]
async fn concurrent_handlers_resume_before_the_first_unfinished_event() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let finished_later = Arc::new(Notify::new());
        let server_finished_later = finished_later.clone();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let hello = json!({"op":10,"d":{"heartbeat_interval":500}});
            let slow =
                json!({"op":0,"t":"CHANNEL_UPDATE","s":2,"d":{"id":"10","type":0,"name":"slow"}});
            let fast =
                json!({"op":0,"t":"CHANNEL_UPDATE","s":3,"d":{"id":"10","type":0,"name":"fast"}});
            let fail = json!({"op":0,"t":"LATER_FAILURE","s":4,"d":{}});
            let mut socket = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(&mut socket, hello.clone()).await;
            assert_eq!(next_packet(&mut socket).await["op"], 2);
            packet(
                &mut socket,
                json!({"op":0,"t":"READY","s":1,"d":{"session_id":"dispatch-test"}}),
            )
            .await;
            packet(&mut socket, slow.clone()).await;
            packet(&mut socket, fast.clone()).await;
            server_finished_later.notified().await;
            packet(&mut socket, fail.clone()).await;

            let mut resumed = accept_async(listener.accept().await.unwrap().0)
                .await
                .unwrap();
            packet(&mut resumed, hello).await;
            assert_eq!(
                next_packet(&mut resumed).await,
                json!({"op":6,"d":{
                    "token":"test-token","session_id":"dispatch-test","seq":1
                }})
            );
            for event in [slow, fast, fail, json!({"op":0,"t":"RESUMED","s":5,"d":{}})] {
                packet(&mut resumed, event).await;
            }
            assert_eq!(next_packet(&mut resumed).await, json!({"op":1,"d":5}));
            resumed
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
                dispatch: DispatchMode::Concurrent {
                    max_in_flight: NonZeroUsize::new(2).unwrap(),
                },
                reconnect: ReconnectPolicy {
                    initial: Duration::from_millis(10),
                    maximum: Duration::from_millis(50),
                },
                ..SessionOptions::default()
            })
            .unwrap();
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut visits = [0; 3];
        let session_ref = &session;
        let result = session
            .run(|event| {
                let sequence = event.sequence.unwrap();
                let first = if (2..=4).contains(&sequence) {
                    visits[sequence as usize - 2] += 1;
                    visits[sequence as usize - 2] == 1
                } else {
                    false
                };
                let cancelled = cancelled.clone();
                let finished_later = finished_later.clone();
                async move {
                    if first {
                        match sequence {
                            2 => {
                                let _cancellation = Cancellation(cancelled);
                                std::future::pending::<()>().await;
                            }
                            3 => {
                                let channel = session_ref.state().channel("10").unwrap();
                                assert_eq!(channel.name.as_deref(), Some("fast"));
                                finished_later.notify_one();
                            }
                            4 => return Err(Error::Gateway("simulated later handler failure")),
                            _ => {}
                        }
                    }
                    Ok(())
                }
            })
            .await;
        assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        assert!(cancelled.load(Ordering::Relaxed));
        assert_eq!(visits, [2, 2, 2]);
        server.await.unwrap();
    })
    .await
    .unwrap();
}
