use futures_util::{SinkExt, StreamExt};
use micup::{
    Error, MicupClient, SessionOptions, gateway,
    model::{CommandDefinition, Interaction, Message, MessageBody},
    rest::Method,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::timeout,
};
use tokio_tungstenite::{
    WebSocketStream, accept_async,
    tungstenite::{
        Message as Frame,
        protocol::{CloseFrame, frame::coding::CloseCode},
    },
};

async fn read_request(listener: &TcpListener) -> (TcpStream, String, Vec<u8>) {
    let (mut socket, _) = listener.accept().await.unwrap();
    let mut bytes = Vec::new();
    let header_end = loop {
        let count = socket.read_buf(&mut bytes).await.unwrap();
        assert!(count > 0);
        if let Some(index) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
            break index + 4;
        }
    };
    let head = std::str::from_utf8(&bytes[..header_end])
        .unwrap()
        .to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| {
            line.strip_prefix("content-length: ")
                .map(|value| value.parse::<usize>().unwrap())
        })
        .unwrap_or_default();
    while bytes.len() < header_end + length {
        assert!(socket.read_buf(&mut bytes).await.unwrap() > 0);
    }
    (
        socket,
        head,
        bytes[header_end..header_end + length].to_vec(),
    )
}

async fn reply(mut socket: TcpStream, status: &str, extra: &str, body: Value) {
    let body = body.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

async fn discover(listener: &TcpListener, api: &str, gateway: &str) {
    let (socket, head, _) = read_request(listener).await;
    assert!(head.starts_with("get /.well-known/fluxer http/1.1"));
    assert!(!head.contains("authorization:"));
    reply(
        socket,
        "200 OK",
        "",
        json!({"endpoints": {"api_public": api, "gateway": gateway}}),
    )
    .await;
}

#[tokio::test]
async fn discovers_and_retries_message_using_advertised_api_path() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://{addr}");
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api/v1/"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            for attempt in 0..2 {
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
                assert!(head.contains("authorization: bot test-token\r\n"));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"content": "pong"})
                );
                if attempt == 0 {
                    reply(
                        socket,
                        "429 Too Many Requests",
                        "retry-after: 0.025\r\n",
                        json!({"global": true}),
                    )
                    .await;
                } else {
                    reply(
                        socket,
                        "200 OK",
                        "",
                        json!({
                            "id": "11", "channel_id": "10",
                            "author": {"id": "12", "username": "bot", "bot": true},
                            "content": "pong"
                        }),
                    )
                    .await;
                }
            }
        });
        let client = MicupClient::connect_to(&origin, "test-token")
            .await
            .unwrap();
        assert!(matches!(
            client
                .rest
                .request::<Value>(Method::GET, &["..", "outside"], &[], None)
                .await,
            Err(Error::Configuration(_))
        ));
        let message = client
            .rest
            .send_message("10", &MessageBody::text("pong"))
            .await
            .unwrap();
        assert_eq!(message.id, "11");
        assert!(message.author.bot);
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn refuses_cross_origin_api_discovery() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, "http://localhost:1/api", &format!("ws://{addr}")).await;
        });
        assert!(matches!(
            MicupClient::connect_to(&format!("http://{addr}"), "test-token").await,
            Err(Error::Discovery("Micup API origin mismatch"))
        ));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn registers_guild_command_and_posts_interaction_callback() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server =
            tokio::spawn(async move {
                discover(
                    &listener,
                    &format!("http://{addr}/api"),
                    &format!("ws://{addr}/gateway"),
                )
                .await;
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with("post /api/applications/12/guilds/10/commands http/1.1"));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "type": 1, "name": "ping", "description": "Ping the bot"
                    })
                );
                reply(socket, "200 OK", "", json!({
                "id": "13", "application_id": "12", "guild_id": "10", "name": "ping", "type": 1
            })).await;

                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with(
                    "post /api/interactions/14/token%2fwith%3fdelimiters/callback http/1.1"
                ));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "type": 4, "data": {"content": "pong"}
                    })
                );
                reply(socket, "200 OK", "", json!({"ok": true})).await;
            });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let command = client
            .rest
            .create_command(
                "12",
                Some("10"),
                &CommandDefinition::slash("ping", "Ping the bot"),
            )
            .await
            .unwrap();
        assert_eq!(command.id, "13");
        let interaction: Interaction = serde_json::from_value(json!({
            "id": "14", "application_id": "12", "token": "token/with?delimiters",
            "type": 2, "data": {"name": "ping"}
        }))
        .unwrap();
        client
            .rest
            .respond(&interaction, &MessageBody::text("pong"))
            .await
            .unwrap();
        server.await.unwrap();
    })
    .await
    .unwrap();
}

async fn packet(socket: &mut WebSocketStream<TcpStream>, value: Value) {
    socket
        .send(Frame::Text(value.to_string().into()))
        .await
        .unwrap();
}

async fn next_packet(socket: &mut WebSocketStream<TcpStream>) -> Value {
    let frame = socket.next().await.unwrap().unwrap();
    serde_json::from_str(frame.to_text().unwrap()).unwrap()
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
                assert_eq!(next_packet(&mut gateway).await, json!({"op": 1, "d": 2}));
                gateway.close(Some(CloseFrame {code: CloseCode::from(4004), reason: "test shutdown".into()})).await.unwrap();
            }
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let session = client.new_session(SessionOptions::default()).unwrap();
        let mut received = 0;
        let result = session.run(|event| {
            if event.name == gateway::MESSAGE_CREATE {
                received += 1;
            }
            let received = received;
            let heartbeat_seen = heartbeat_seen.clone();
            async move {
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
        assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        assert_eq!(received, 2);
        server.await.unwrap();
    }).await.unwrap();
}
