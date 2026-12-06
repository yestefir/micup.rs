use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

pub async fn read_request(listener: &TcpListener) -> (TcpStream, String, Vec<u8>) {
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

pub async fn reply(mut socket: TcpStream, status: &str, extra: &str, body: Value) {
    let body = body.to_string();
    let response = format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n{extra}\r\n{body}",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
}

pub async fn discover(listener: &TcpListener, api: &str, gateway: &str) {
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
