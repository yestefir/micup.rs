mod connection;
mod dispatch;
mod generation;
mod identify;
mod inventory;
mod lifecycle;
mod presence;

pub use dispatch::DispatchMode;
pub(crate) use identify::IdentifyGate;
pub use identify::{BeforeIdentify, DEFAULT_IDENTIFY_INTERVAL};
pub use inventory::GuildMemberInventory;
pub use lifecycle::{GatewayLifecycle, ReconnectPolicy};

use super::{
    ENCODING, Event, GatewayError, GatewaySender, MemberPacing, PROTOCOL_VERSION, Shard, VoiceEvent,
};
use crate::{Error, GatewayState, Logger, RestClient, Result};
use inventory::MemberInventory;
use reqwest::Url;
use serde_json::Value;
use std::{
    future::Future,
    sync::{Arc, Mutex as SyncMutex},
    time::Duration,
};
use tokio::{
    sync::{Mutex, broadcast, watch},
    time::sleep,
};

pub(crate) type DispatchObserver<'a> = &'a (dyn Fn(&Event) + Send + Sync);

#[derive(Clone, Debug, Default)]
pub struct SessionOptions {
    pub shard: Shard,
    pub ignored_events: Vec<String>,
    pub flags: u64,
    pub presence: Option<Value>,
    /// Enables Micup's bidirectional Zstandard stream for this session.
    pub compress: bool,
    /// Fetches each guild's complete member inventory in the background.
    pub track_members: bool,
    pub logger: Option<Logger>,
    pub reconnect: ReconnectPolicy,
    pub dispatch: DispatchMode,
    /// Runs before a fresh IDENTIFY, including after session invalidation.
    pub before_identify: Option<BeforeIdentify>,
}

pub struct Session {
    endpoint: Url,
    token: Arc<str>,
    identify: Arc<IdentifyGate>,
    identify_interval: Duration,
    member_pacing: Arc<Mutex<MemberPacing>>,
    options: SessionOptions,
    progress: Mutex<Progress>,
    connection: SyncMutex<Option<GatewaySender>>,
    voice_events: broadcast::Sender<VoiceEvent>,
    lifecycle: broadcast::Sender<GatewayLifecycle>,
    gateway_errors: broadcast::Sender<GatewayError>,
    state: GatewayState,
    inventory: Option<MemberInventory>,
    pub(super) rest: RestClient,
    presence: watch::Sender<Option<Value>>,
    ready: watch::Sender<bool>,
    latency: SyncMutex<Option<Duration>>,
}

#[derive(Default)]
struct Progress {
    session_id: Option<String>,
    sequence: Option<u64>,
    ready: bool,
}

impl Progress {
    fn resume(&self) -> Option<(&str, u64)> {
        self.session_id.as_deref().zip(self.sequence)
    }
}

impl Session {
    pub(crate) fn new(
        endpoint: &Url,
        token: Arc<str>,
        identify: Arc<IdentifyGate>,
        identify_interval: Duration,
        member_pacing: Arc<Mutex<MemberPacing>>,
        options: SessionOptions,
        rest: &RestClient,
    ) -> Result<Self> {
        let Shard { id, count } = options.shard;
        if id >= count {
            return Err(Error::Configuration("invalid Micup shard configuration"));
        }
        options.reconnect.validate()?;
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
        {
            let mut params = endpoint.query_pairs_mut();
            params
                .clear()
                .extend_pairs(query)
                .append_pair("v", PROTOCOL_VERSION)
                .append_pair("encoding", ENCODING);
            if options.compress {
                params
                    .append_pair("compress", "zstd-stream")
                    .append_pair("stream", "1");
            }
        }
        let inventory = options.track_members.then(MemberInventory::default);
        let presence = watch::channel(options.presence.clone()).0;
        Ok(Self {
            endpoint,
            token,
            identify,
            identify_interval,
            member_pacing,
            options,
            progress: Mutex::default(),
            connection: SyncMutex::new(None),
            voice_events: broadcast::channel(64).0,
            lifecycle: broadcast::channel(32).0,
            gateway_errors: broadcast::channel(8).0,
            state: GatewayState::default(),
            inventory,
            rest: rest.clone(),
            presence,
            ready: watch::channel(false).0,
            latency: SyncMutex::new(None),
        })
    }

    pub fn shard(&self) -> Shard {
        self.options.shard
    }

    pub fn state(&self) -> &GatewayState {
        &self.state
    }

    /// Returns member IDs and bot flags for guilds observed by this shard.
    pub fn member_inventories(&self) -> Vec<GuildMemberInventory> {
        self.inventory
            .as_ref()
            .map_or_else(Vec::new, MemberInventory::snapshots)
    }

    fn clear_state(&self) {
        self.state.clear();
        if let Some(inventory) = &self.inventory {
            inventory.clear();
        }
    }

    pub fn session_id(&self) -> Option<String> {
        self.sender().ok()?.session_id().map(str::to_owned)
    }

    pub fn is_ready(&self) -> bool {
        *self.ready.borrow()
    }

    /// The most recently acknowledged heartbeat round trip on this connection.
    pub fn latency(&self) -> Option<Duration> {
        *self
            .latency
            .lock()
            .expect("heartbeat latency lock poisoned")
    }

    /// Waits for READY or RESUMED. Drive the session with `run` while waiting.
    pub async fn wait_ready(&self) {
        let mut ready = self.ready.subscribe();
        let _ = ready.wait_for(|ready| *ready).await;
    }

    pub fn voice_events(&self) -> broadcast::Receiver<VoiceEvent> {
        self.voice_events.subscribe()
    }

    pub fn sender(&self) -> Result<GatewaySender> {
        self.connection
            .lock()
            .expect("connection lock poisoned")
            .clone()
            .ok_or(Error::GatewayDisconnected)
    }

    pub async fn send(&self, opcode: u8, data: Value) -> Result<()> {
        self.sender()?.send(opcode, data).await
    }

    /// Runs one shard until a fatal close or until the caller drops this future.
    /// A failed handler can be retried after reconnecting from the last processed sequence.
    pub async fn run<H, F>(&self, handle: H) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        self.run_observed(handle, None).await
    }

    /// Runs one WebSocket connection and returns when it ends, even for a retryable close.
    /// The server can reset the session and request a new IDENTIFY on that connection.
    /// Calling `run_once` again uses this session's last processed sequence to resume.
    pub async fn run_once<H, F>(&self, handle: H) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        self.run_session(handle, None, false).await
    }

    pub(crate) async fn run_observed<H, F>(
        &self,
        handle: H,
        observer: Option<DispatchObserver<'_>>,
    ) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        self.run_session(handle, observer, true).await
    }

    async fn run_session<H, F>(
        &self,
        mut handle: H,
        observer: Option<DispatchObserver<'_>>,
        reconnect: bool,
    ) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        let mut progress = self
            .progress
            .try_lock()
            .map_err(|_| Error::Configuration("Micup Gateway session is already running"))?;
        if progress.resume().is_none() {
            self.clear_state();
        }
        let mut backoff = self.options.reconnect.initial;
        loop {
            progress.ready = false;
            let result = self
                .run_connection(&mut progress, &mut handle, observer)
                .await;
            let close_code = result.as_ref().err().and_then(Error::gateway_close_code);
            let fatal = result.as_ref().is_err_and(Error::is_fatal_gateway_close);
            if result.as_ref().is_err_and(Error::resets_gateway_session) {
                *progress = Progress::default();
                self.clear_state();
                self.publish_lifecycle(GatewayLifecycle::SessionReset);
            }
            if fatal || !reconnect {
                self.publish_lifecycle(GatewayLifecycle::Disconnected {
                    close_code,
                    retry_in: None,
                });
                return result;
            }
            if progress.ready {
                backoff = self.options.reconnect.initial;
            }
            self.publish_lifecycle(GatewayLifecycle::Disconnected {
                close_code,
                retry_in: Some(backoff),
            });
            sleep(backoff).await;
            backoff = backoff
                .saturating_mul(2)
                .min(self.options.reconnect.maximum);
        }
    }
}
