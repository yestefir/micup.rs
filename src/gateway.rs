use crate::{Error, Result, USER_AGENT};
use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{collections::VecDeque, future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::{
    net::TcpStream,
    sync::Mutex,
    time::{Instant, MissedTickBehavior, interval_at, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async_with_config,
    tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig},
};

pub const READY: &str = "READY";
pub const RESUMED: &str = "RESUMED";
pub const MESSAGE_CREATE: &str = "MESSAGE_CREATE";
pub const INTERACTION_CREATE: &str = "INTERACTION_CREATE";

const DISPATCH: u8 = 0;
const HEARTBEAT: u8 = 1;
const IDENTIFY: u8 = 2;
const RESUME: u8 = 6;
const RECONNECT: u8 = 7;
const INVALID_SESSION: u8 = 9;
const HELLO: u8 = 10;
const HEARTBEAT_ACK: u8 = 11;
const MAX_MESSAGE: usize = 8 << 20;
const MAX_DISPATCH_QUEUE: usize = 128;
const MAX_DISPATCH_BYTES: usize = 16 << 20;
const MIN_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(15);
const IDENTIFY_SPACING: Duration = Duration::from_secs(5);

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
pub(crate) type IdentifyGate = Mutex<Option<Instant>>;

#[derive(Clone, Copy, Debug)]
pub struct Shard {
    pub id: u32,
    pub count: u32,
}

impl Default for Shard {
    fn default() -> Self {
        Self { id: 0, count: 1 }
    }
}

impl Shard {
    pub fn for_guild(guild_id: u64, count: u32) -> Option<u32> {
        (count != 0).then(|| ((guild_id >> 22) % u64::from(count)) as u32)
    }
}

#[derive(Clone, Debug, Default)]
pub struct SessionOptions {
    pub shard: Shard,
    pub ignored_events: Vec<String>,
    pub flags: u64,
    pub presence: Option<Value>,
}

/// A Gateway dispatch. Use `decode` with an SDK model or your own payload type.
#[derive(Clone)]
pub struct Event {
    pub name: String,
    pub data: Value,
    pub sequence: Option<u64>,
    pub shard_id: u32,
}

impl Event {
    pub fn decode<T: DeserializeOwned>(&self) -> Result<T> {
        Ok(T::deserialize(&self.data)?)
    }
}

pub struct Session {
    endpoint: Url,
    token: Arc<str>,
    identify: Arc<IdentifyGate>,
    options: SessionOptions,
}

pub struct ShardManager {
    pub(crate) sessions: Vec<Session>,
}

impl ShardManager {
    /// Runs all shards until a fatal close or until the caller drops this future.
    pub async fn run<H, F>(&self, handle: H) -> Result<()>
    where
        H: Fn(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        futures_util::future::try_join_all(
            self.sessions.iter().map(|session| session.run(&handle)),
        )
        .await?;
        Ok(())
    }
}

#[derive(Deserialize)]
struct Packet {
    op: u8,
    #[serde(default)]
    d: Value,
    s: Option<u64>,
    t: Option<String>,
}

#[derive(Default)]
struct Progress {
    session_id: Option<String>,
    sequence: Option<u64>,
    ready: bool,
}

struct QueuedEvent {
    event: Event,
    bytes: usize,
}

struct Processing<F> {
    handler: Pin<Box<F>>,
    sequence: Option<u64>,
    session_id: Option<String>,
    ready: bool,
}

impl Session {
    pub(crate) fn new(
        endpoint: &Url,
        token: Arc<str>,
        identify: Arc<IdentifyGate>,
        options: SessionOptions,
    ) -> Result<Self> {
        let Shard { id, count } = options.shard;
        if id >= count {
            return Err(Error::Configuration("invalid Micup shard configuration"));
        }
        if options.ignored_events.len() > 256
            || options.ignored_events.iter().any(|name| {
                name.is_empty()
                    || !name.bytes().all(|byte| {
                        byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            })
        {
            return Err(Error::Configuration("invalid Micup ignored events"));
        }
        let query: Vec<_> = endpoint
            .query_pairs()
            .filter(|(key, _)| !matches!(key.as_ref(), "v" | "encoding" | "compress" | "stream"))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        let mut endpoint = endpoint.clone();
        endpoint
            .query_pairs_mut()
            .clear()
            .extend_pairs(query)
            .append_pair("v", "1")
            .append_pair("encoding", "json");
        Ok(Self {
            endpoint,
            token,
            identify,
            options,
        })
    }

    /// Runs one shard until a fatal close or until the caller drops this future.
    /// A failed handler can be retried after reconnecting from the last processed sequence.
    pub async fn run<H, F>(&self, mut handle: H) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        let mut progress = Progress::default();
        let mut backoff = MIN_BACKOFF;
        loop {
            progress.ready = false;
            let result = self.run_connection(&mut progress, &mut handle).await;
            if let Err(Error::GatewayClosed(code)) = result {
                match code {
                    4001 | 4002 | 4003 | 4004 | 4005 | 4010..=4012 => {
                        return Err(Error::GatewayClosed(code));
                    }
                    4007 | 4009 => progress = Progress::default(),
                    _ => {}
                }
            }
            if progress.ready {
                backoff = MIN_BACKOFF;
            }
            sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }

    async fn run_connection<H, F>(&self, progress: &mut Progress, handle: &mut H) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        let mut request = self
            .endpoint
            .as_str()
            .into_client_request()
            .map_err(|_| Error::Gateway("invalid Micup Gateway request"))?;
        request
            .headers_mut()
            .insert("user-agent", USER_AGENT.parse().expect("static header"));
        let resume = progress.session_id.as_ref().zip(progress.sequence);
        let mut identify_slot = match resume {
            Some(_) => None,
            None => {
                let slot = self.identify.lock().await;
                if let Some(next) = *slot {
                    sleep_until(next).await;
                }
                Some(slot)
            }
        };
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_MESSAGE))
            .max_frame_size(Some(MAX_MESSAGE));
        let (mut socket, _) = timeout(
            Duration::from_secs(10),
            connect_async_with_config(request, Some(config), false),
        )
        .await
        .map_err(|_| Error::Gateway("Micup Gateway connection timed out"))?
        .map_err(|_| Error::Gateway("Micup Gateway connection failed"))?;
        let heartbeat_ms = timeout(Duration::from_secs(10), receive_hello(&mut socket))
            .await
            .map_err(|_| Error::Gateway("Micup Gateway HELLO timed out"))??;

        if let Some((session_id, sequence)) = resume {
            send(
                &mut socket,
                RESUME,
                json!({ "token": &*self.token, "session_id": session_id, "seq": sequence }),
            )
            .await?;
        } else {
            let mut data = json!({
                "token": &*self.token,
                "properties": {"os": std::env::consts::OS, "browser": "micup.rs", "device": "micup.rs"},
                "shard": [self.options.shard.id, self.options.shard.count],
            });
            if !self.options.ignored_events.is_empty() {
                data["ignored_events"] = json!(self.options.ignored_events);
            }
            if let Some(presence) = &self.options.presence {
                data["presence"] = presence.clone();
            }
            if self.options.flags != 0 {
                data["flags"] = json!(self.options.flags);
            }
            let sent = send(&mut socket, IDENTIFY, data).await;
            if let Some(mut slot) = identify_slot.take() {
                *slot = Some(Instant::now() + IDENTIFY_SPACING);
            }
            sent?;
        }

        let period = Duration::from_millis(heartbeat_ms);
        let mut heartbeat = interval_at(Instant::now() + period, period);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut acknowledged = true;
        let mut processing: Option<Processing<F>> = None;
        let mut queue = VecDeque::<QueuedEvent>::new();
        let mut queued_bytes = 0;

        loop {
            if processing.is_none()
                && let Some(QueuedEvent { event, bytes }) = queue.pop_front()
            {
                queued_bytes -= bytes;
                let session_id = if event.name == READY {
                    Some(
                        event.data["session_id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or(Error::Gateway("Micup READY did not include a session ID"))?
                            .to_owned(),
                    )
                } else {
                    None
                };
                processing = Some(Processing {
                    sequence: event.sequence,
                    ready: matches!(event.name.as_str(), READY | RESUMED),
                    session_id,
                    handler: Box::pin(handle(event)),
                });
            }
            tokio::select! {
                result = async { processing.as_mut().expect("active handler").handler.as_mut().await }, if processing.is_some() => {
                    result?;
                    let completed = processing.take().expect("active handler");
                    if let Some(session_id) = completed.session_id {
                        progress.session_id = Some(session_id);
                        progress.sequence = None;
                    }
                    if let Some(sequence) = completed.sequence {
                        progress.sequence = Some(sequence);
                    }
                    progress.ready |= completed.ready;
                }
                _ = heartbeat.tick() => {
                    if !acknowledged {
                        return Err(Error::Gateway("Micup Gateway heartbeat was not acknowledged"));
                    }
                    acknowledged = false;
                    send(&mut socket, HEARTBEAT, json!(progress.sequence)).await?;
                }
                packet = receive(&mut socket) => {
                    let (packet, bytes) = packet?;
                    match packet.op {
                        HEARTBEAT_ACK => acknowledged = true,
                        HEARTBEAT => send(&mut socket, HEARTBEAT, json!(progress.sequence)).await?,
                        RECONNECT => return Ok(()),
                        INVALID_SESSION => {
                            *progress = Progress::default();
                            return Ok(());
                        }
                        HELLO => return Err(Error::Gateway("duplicate Micup Gateway HELLO")),
                        DISPATCH => {
                            let name = packet.t.filter(|name| !name.is_empty())
                                .ok_or(Error::Gateway("Micup Gateway dispatch has no name"))?;
                            if queue.len() >= MAX_DISPATCH_QUEUE || queued_bytes + bytes > MAX_DISPATCH_BYTES {
                                return Err(Error::Gateway("Micup Gateway dispatch queue is full"));
                            }
                            queued_bytes += bytes;
                            queue.push_back(QueuedEvent {
                                bytes,
                                event: Event { name, data: packet.d, sequence: packet.s, shard_id: self.options.shard.id },
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

async fn receive_hello(socket: &mut Socket) -> Result<u64> {
    let (packet, _) = receive(socket).await?;
    if packet.op == HELLO
        && let Some(interval) = packet.d["heartbeat_interval"].as_u64()
        && (100..=3_600_000).contains(&interval)
    {
        return Ok(interval);
    }
    Err(Error::Gateway("invalid Micup Gateway HELLO"))
}

async fn receive(socket: &mut Socket) -> Result<(Packet, usize)> {
    while let Some(frame) = socket.next().await {
        let frame = frame.map_err(|_| Error::Gateway("Micup Gateway read failed"))?;
        let bytes = match frame {
            Message::Text(text) => return Ok((serde_json::from_str(&text)?, text.len())),
            Message::Binary(bytes) => bytes,
            Message::Close(Some(frame)) => return Err(Error::GatewayClosed(frame.code.into())),
            Message::Close(None) => break,
            _ => continue,
        };
        return Ok((serde_json::from_slice(&bytes)?, bytes.len()));
    }
    Err(Error::Gateway("Micup Gateway disconnected"))
}

async fn send(socket: &mut Socket, opcode: u8, data: Value) -> Result<()> {
    let packet = json!({ "op": opcode, "d": data }).to_string();
    if packet.len() > 16_384 {
        return Err(Error::Configuration(
            "Micup Gateway command exceeded the size limit",
        ));
    }
    timeout(
        Duration::from_secs(5),
        socket.send(Message::Text(packet.into())),
    )
    .await
    .map_err(|_| Error::Gateway("Micup Gateway write timed out"))?
    .map_err(|_| Error::Gateway("Micup Gateway write failed"))
}
