use super::{MAX_MESSAGE, OP_HELLO, Packet, commands::encode_packet, compression::Compression};
use crate::{Error, Result, USER_AGENT};
use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use serde_json::Value;
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

pub(super) struct Socket {
    websocket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    compression: Option<Compression>,
}

impl Socket {
    pub(super) async fn open(endpoint: &Url, compress: bool) -> Result<Self> {
        let mut request = endpoint
            .as_str()
            .into_client_request()
            .map_err(|_| Error::Gateway("invalid Micup Gateway request"))?;
        request
            .headers_mut()
            .insert("user-agent", USER_AGENT.parse().expect("static header"));
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        let (websocket, _) = timeout(
            Duration::from_secs(10),
            connect_async_with_config(request, Some(config), false),
        )
        .await
        .map_err(|_| Error::Gateway("Micup Gateway connection timed out"))?
        .map_err(|_| Error::Gateway("Micup Gateway connection failed"))?;
        Ok(Self {
            websocket,
            compression: compress.then(Compression::new).transpose()?,
        })
    }
}

pub(super) async fn receive_hello(socket: &mut Socket) -> Result<u64> {
    let (packet, _) = receive(socket).await?;
    if packet.op == OP_HELLO
        && let Some(interval) = packet.d["heartbeat_interval"].as_u64()
        && (100..=3_600_000).contains(&interval)
    {
        return Ok(interval);
    }
    Err(Error::Gateway("invalid Micup Gateway HELLO"))
}

pub(super) async fn receive(socket: &mut Socket) -> Result<(Packet, usize)> {
    loop {
        if let Some(compression) = &mut socket.compression
            && let Some(packet) = compression.next()?
        {
            return Ok(packet);
        }
        let Some(frame) = socket.websocket.next().await else {
            break;
        };
        match frame.map_err(|_| Error::Gateway("Micup Gateway read failed"))? {
            Message::Text(text) if socket.compression.is_none() => {
                return Ok((serde_json::from_str(&text)?, text.len()));
            }
            Message::Text(_) => {
                return Err(Error::Gateway(
                    "Micup Gateway sent text on a compressed connection",
                ));
            }
            Message::Binary(bytes) => match &mut socket.compression {
                Some(compression) => compression.ingest(&bytes)?,
                None => return Ok((serde_json::from_slice(&bytes)?, bytes.len())),
            },
            Message::Close(Some(frame)) => {
                let code = frame.code.into();
                let reason = frame.reason.to_string();
                return Err(if reason.is_empty() {
                    Error::GatewayClosed(code)
                } else {
                    Error::GatewayClosedWithReason { code, reason }
                });
            }
            Message::Close(None) => break,
            _ => {}
        }
    }
    Err(Error::Gateway("Micup Gateway disconnected"))
}

pub(super) async fn send(socket: &mut Socket, opcode: u8, data: Value) -> Result<()> {
    write_packet(socket, encode_packet(opcode, data)?).await
}

pub(super) async fn write_packet(socket: &mut Socket, packet: String) -> Result<()> {
    let frame = match &mut socket.compression {
        Some(compression) => Message::Binary(compression.encode(packet.as_bytes())?.into()),
        None => Message::Text(packet.into()),
    };
    timeout(Duration::from_secs(5), socket.websocket.send(frame))
        .await
        .map_err(|_| Error::Gateway("Micup Gateway write timed out"))?
        .map_err(|_| Error::Gateway("Micup Gateway write failed"))
}
