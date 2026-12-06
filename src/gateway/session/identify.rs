use super::{Session, Shard, presence::active_payload};
use crate::{
    Result,
    gateway::{
        OP_IDENTIFY,
        commands::encode_packet,
        socket::{Socket, write_packet},
    },
};
use serde_json::{Value, json};
use std::{fmt, future::Future, pin::Pin, sync::Arc, time::Duration};
use tokio::{
    sync::{Mutex, MutexGuard, watch},
    time::{Instant, sleep_until},
};

pub const DEFAULT_IDENTIFY_INTERVAL: Duration = Duration::from_secs(5);

pub(crate) type IdentifyGate = Mutex<Option<IdentifyAttempt>>;

#[derive(Clone, Copy)]
pub(crate) struct IdentifyAttempt {
    at: Instant,
    interval: Duration,
}

type IdentifyFuture = Pin<Box<dyn Future<Output = Result<()>> + Send>>;

/// An async hook for coordinating fresh Gateway IDENTIFY attempts across processes.
#[derive(Clone)]
pub struct BeforeIdentify(Arc<dyn Fn(Shard) -> IdentifyFuture + Send + Sync>);

impl BeforeIdentify {
    /// The callback receives the shard and can decline IDENTIFY by returning an error.
    /// The runner drops the callback future when the connection or run is cancelled.
    pub fn new<F, Fut>(callback: F) -> Self
    where
        F: Fn(Shard) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        Self(Arc::new(move |shard| Box::pin(callback(shard))))
    }
}

impl fmt::Debug for BeforeIdentify {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BeforeIdentify").finish_non_exhaustive()
    }
}

impl Session {
    pub(super) async fn wait_for_identify(
        &self,
    ) -> Result<MutexGuard<'_, Option<IdentifyAttempt>>> {
        if let Some(hook) = &self.options.before_identify {
            (hook.0)(self.shard()).await?;
        }
        let slot = self.identify.lock().await;
        if let Some(last) = *slot {
            let interval = last.interval.max(self.identify_interval);
            sleep_until(last.at + interval).await;
        }
        Ok(slot)
    }

    pub(super) async fn write_identify(
        &self,
        socket: &mut Socket,
        mut slot: MutexGuard<'_, Option<IdentifyAttempt>>,
        presence: &mut watch::Receiver<Option<Value>>,
    ) -> Result<()> {
        let mut data = json!({
            "token": &*self.token,
            "properties": {"os": std::env::consts::OS, "browser": "micup.rs", "device": "micup.rs"},
            "shard": [self.options.shard.id, self.options.shard.count],
        });
        if !self.options.ignored_events.is_empty() {
            data["ignored_events"] = json!(self.options.ignored_events);
        }
        if let Some(presence) = presence.borrow_and_update().clone() {
            data["presence"] = active_payload(presence);
        }
        if self.options.flags != 0 {
            data["flags"] = json!(self.options.flags);
        }
        let packet = encode_packet(OP_IDENTIFY, data)?;
        // Reserve the interval before writing in case the runner is cancelled mid-send.
        let attempt = IdentifyAttempt {
            at: Instant::now(),
            interval: self.identify_interval,
        };
        *slot = Some(attempt);
        let sent = write_packet(socket, packet).await;
        *slot = Some(IdentifyAttempt {
            at: Instant::now(),
            ..attempt
        });
        sent
    }
}
