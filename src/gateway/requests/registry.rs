use crate::{Error, Result, gateway::OP_REQUEST_GUILD_MEMBERS, window::Window};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex as SyncMutex},
    time::Duration,
};
use tokio::{
    sync::{Mutex, Semaphore, mpsc},
    time::{Instant, sleep_until},
};

const FULL_LIST_INTERVAL: Duration = Duration::from_secs(30);

pub(crate) struct MemberPacing {
    account: Window,
    full_lists: HashMap<String, Instant>,
}

impl Default for MemberPacing {
    fn default() -> Self {
        Self {
            account: Window::new(10, Duration::from_secs(10)),
            full_lists: HashMap::new(),
        }
    }
}

pub(in crate::gateway) struct Requests {
    member_pacing: Arc<Mutex<MemberPacing>>,
    pub(super) member_slots: Semaphore,
    pub(super) count_slots: Semaphore,
    pending: SyncMutex<Option<HashMap<String, Pending>>>,
}

struct Pending {
    event: &'static str,
    opcode: u8,
    replies: mpsc::Sender<Result<Value>>,
}

pub(super) struct Request<'a> {
    owner: &'a Requests,
    nonce: String,
    replies: mpsc::Receiver<Result<Value>>,
}

impl Requests {
    pub(in crate::gateway) fn new(member_pacing: Arc<Mutex<MemberPacing>>) -> Self {
        Self {
            member_pacing,
            member_slots: Semaphore::new(1),
            count_slots: Semaphore::new(2),
            pending: SyncMutex::new(Some(HashMap::new())),
        }
    }

    pub(in crate::gateway) fn close(&self) {
        self.member_slots.close();
        self.count_slots.close();
        self.pending.lock().expect("request lock poisoned").take();
    }

    pub(in crate::gateway) fn dispatch(&self, event: &str, data: &Value) {
        let Some(nonce) = data["nonce"]
            .as_str()
            .or_else(|| data["meta"]["nonce"].as_str())
        else {
            return;
        };
        let mut requests = self.pending.lock().expect("request lock poisoned");
        let Some(requests) = requests.as_mut() else {
            return;
        };
        let Some(pending) = requests.get(nonce) else {
            return;
        };
        let reply = if event == pending.event {
            Ok(data.clone())
        } else if event == "RATE_LIMITED" {
            let retry_after = data["retry_after"]
                .as_f64()
                .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
                .unwrap_or_default();
            Err(Error::GatewayRateLimited {
                opcode: pending.opcode,
                retry_after,
            })
        } else {
            return;
        };
        if pending.replies.try_send(reply).is_err() {
            requests.remove(nonce);
        }
    }

    pub(super) fn register(&self, opcode: u8, event: &'static str) -> Result<Request<'_>> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes[..12])
            .map_err(|_| Error::Gateway("could not create a Micup request nonce"))?;
        let nonce = format!("{:024x}", u128::from_le_bytes(bytes));
        let (send, replies) = mpsc::channel(16);
        self.pending
            .lock()
            .expect("request lock poisoned")
            .as_mut()
            .ok_or(Error::GatewayDisconnected)?
            .insert(
                nonce.clone(),
                Pending {
                    event,
                    opcode,
                    replies: send,
                },
            );
        Ok(Request {
            owner: self,
            nonce,
            replies,
        })
    }

    pub(super) async fn pace_members(&self, guild_id: &str, full: bool) -> Result<()> {
        loop {
            let mut pacing = self.member_pacing.lock().await;
            let now = Instant::now();
            if full
                && let Some(until) = pacing
                    .full_lists
                    .get(guild_id)
                    .filter(|until| **until > now)
            {
                return Err(Error::GatewayRateLimited {
                    opcode: OP_REQUEST_GUILD_MEMBERS,
                    retry_after: *until - now,
                });
            }
            let available = pacing.account.available(now);
            if available <= now {
                pacing.account.record(now);
                if full {
                    pacing.full_lists.retain(|_, until| *until > now);
                    pacing
                        .full_lists
                        .insert(guild_id.into(), now + FULL_LIST_INTERVAL);
                }
                return Ok(());
            }
            drop(pacing);
            sleep_until(available).await;
        }
    }
}

impl Request<'_> {
    pub(super) fn payload(&self, mut value: Value) -> Value {
        value["nonce"] = json!(self.nonce);
        value
    }

    pub(super) async fn receive<T: DeserializeOwned>(&mut self) -> Result<T> {
        let value = self
            .replies
            .recv()
            .await
            .ok_or(Error::GatewayDisconnected)??;
        Ok(serde_json::from_value(value)?)
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        if let Some(requests) = self
            .owner
            .pending
            .lock()
            .expect("request lock poisoned")
            .as_mut()
        {
            requests.remove(&self.nonce);
        }
    }
}
