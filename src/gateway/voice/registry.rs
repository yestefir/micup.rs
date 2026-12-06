use super::{VoiceEvent, VoiceGrant, grant::GrantPayload, valid_id};
use crate::gateway::voice_refusal_code;
use crate::{Error, Event, GatewayState, Result};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast};

pub(in crate::gateway) struct VoiceRegistry {
    pub(super) state: GatewayState,
    pub(super) join_order: AsyncMutex<()>,
    events: broadcast::Sender<VoiceEvent>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    closed: bool,
    bot_id: Option<String>,
    reservations: HashMap<String, Arc<Notify>>,
    pending: Option<Pending>,
    grants: HashMap<String, VoiceGrant>,
}

struct Pending {
    guild: String,
    channel: String,
    result: Option<Result<VoiceGrant>>,
}

pub(super) struct JoinLease<'a> {
    registry: &'a VoiceRegistry,
    guild: &'a str,
    signal: Arc<Notify>,
}

impl VoiceRegistry {
    pub(in crate::gateway) fn new(
        state: GatewayState,
        events: broadcast::Sender<VoiceEvent>,
    ) -> Self {
        let bot_id = state.bot_id();
        Self {
            state,
            events,
            join_order: AsyncMutex::new(()),
            inner: Mutex::new(Inner {
                bot_id,
                ..Inner::default()
            }),
        }
    }

    pub(super) fn reserve<'a>(&'a self, guild: &'a str) -> Result<JoinLease<'a>> {
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        if inner.closed {
            return Err(Error::GatewayDisconnected);
        }
        if inner.reservations.contains_key(guild) {
            return Err(Error::VoiceJoinPending);
        }
        let signal = Arc::new(Notify::new());
        inner.reservations.insert(guild.into(), signal.clone());
        Ok(JoinLease {
            registry: self,
            guild,
            signal,
        })
    }

    pub(super) fn grant(&self, guild: &str) -> Option<VoiceGrant> {
        self.inner
            .lock()
            .expect("voice registry lock poisoned")
            .grants
            .get(guild)
            .cloned()
    }

    pub(super) fn retire(&self, grant: &VoiceGrant) {
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        if inner.grants.get(&grant.guild_id) == Some(grant) {
            inner.grants.remove(&grant.guild_id);
        }
    }

    pub(in crate::gateway) fn close(&self) {
        self.reset(true, None);
    }

    fn reset(&self, close: bool, bot_id: Option<&str>) {
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        inner.closed = close;
        inner.bot_id = bot_id.map(str::to_owned);
        inner.pending = None;
        for (_, signal) in inner.reservations.drain() {
            signal.notify_one();
        }
        for (_, grant) in inner.grants.drain() {
            self.lost(grant);
        }
    }

    pub(in crate::gateway) fn refuse(&self, data: &Value) {
        let Some(
            code @ (voice_refusal_code::CHANNEL_FULL
            | voice_refusal_code::P2P_CONSENT_REQUIRED
            | voice_refusal_code::P2P_UNAVAILABLE),
        ) = data["code"].as_str()
        else {
            return;
        };
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        let Some(pending) = inner
            .pending
            .as_ref()
            .filter(|pending| pending.result.is_none())
        else {
            return;
        };
        let guild = pending.guild.clone();
        let error = Error::VoiceRefused {
            guild_id: guild.clone(),
            code: code.into(),
        };
        inner.answer(&guild, Err(error));
    }

    pub(in crate::gateway) fn dispatch(&self, name: &str, data: &Value) {
        match name {
            "READY" => self.reset(false, data["user"]["id"].as_str()),
            "VOICE_SERVER_UPDATE" => self.receive_grant(data),
            "VOICE_STATE_UPDATE" => self.receive_state(data),
            _ => {}
        }
    }

    fn receive_state(&self, data: &Value) {
        let Some(guild) = data["guild_id"].as_str() else {
            return;
        };
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        if data["user_id"].as_str() != inner.bot_id.as_deref()
            || inner.bot_id.is_none()
            || data.get("channel_id").is_none()
        {
            return;
        }
        if inner
            .grants
            .get(guild)
            .is_some_and(|grant| Some(grant.channel_id.as_str()) != data["channel_id"].as_str())
            && let Some(grant) = inner.grants.remove(guild)
        {
            self.lost(grant);
        }
    }

    fn receive_grant(&self, data: &Value) {
        let Some(guild) = data["guild_id"].as_str().filter(|id| valid_id(id)) else {
            return;
        };
        let mut inner = self.inner.lock().expect("voice registry lock poisoned");
        let pending = inner
            .pending
            .as_ref()
            .filter(|pending| pending.guild == guild);
        let active = inner.grants.get(guild);
        if pending.is_none() && active.is_none() {
            return;
        }
        let fallback = pending
            .map(|pending| pending.channel.as_str())
            .or_else(|| active.map(|grant| grant.channel_id.as_str()));
        let grant = GrantPayload::deserialize(data)
            .ok()
            .and_then(|payload| payload.complete(fallback));
        if let Some(pending) = pending {
            let result = match grant {
                Some(grant) if grant.channel_id == pending.channel => Ok(grant),
                Some(grant) => Err(Error::VoiceMoved {
                    requested: pending.channel.clone(),
                    granted: grant.channel_id,
                }),
                None => Err(Error::VoiceGrant),
            };
            inner.answer(guild, result);
        } else {
            match grant {
                Some(grant) if Some(&grant) != active => {
                    let previous = inner
                        .grants
                        .insert(guild.into(), grant.clone())
                        .expect("active voice grant");
                    let _ = self.events.send(VoiceEvent::GrantRotated {
                        grant,
                        previous_connection_id: previous.connection_id,
                    });
                }
                None => {
                    if let Some(previous) = inner.grants.remove(guild) {
                        self.lost(previous);
                    }
                }
                _ => {}
            }
        }
    }

    pub(in crate::gateway) fn apply_cache(&self, event: &Event) {
        let departure = if event.name == "VOICE_STATE_UPDATE" {
            event.data["guild_id"]
                .as_str()
                .zip(event.data["user_id"].as_str())
                .and_then(|(guild, user)| {
                    let previous = self.state.voice_state(guild, user)?.channel_id?;
                    if event.data["channel_id"].as_str() == Some(previous.as_str())
                        || self.state.bot_id().as_deref() == Some(user)
                    {
                        return None;
                    }
                    Some((guild, previous))
                })
        } else {
            None
        };
        self.state.apply(event);
        if let Some((guild, channel)) = departure
            && let Some(bot_id) = self.state.bot_id()
            && self.state.voice_members(guild, &channel) == [bot_id]
        {
            let _ = self.events.send(VoiceEvent::Empty {
                guild_id: guild.into(),
                channel_id: channel,
            });
        }
    }

    fn lost(&self, grant: VoiceGrant) {
        let _ = self.events.send(VoiceEvent::Lost {
            guild_id: grant.guild_id,
            channel_id: grant.channel_id,
            connection_id: grant.connection_id,
        });
    }
}

impl Inner {
    fn answer(&mut self, guild: &str, answer: Result<VoiceGrant>) {
        if let Some(pending) = &mut self.pending
            && pending.guild == guild
            && !matches!(pending.result, Some(Err(_)))
        {
            pending.result = Some(answer);
            if let Some(signal) = self.reservations.get(guild) {
                signal.notify_one();
            }
        }
    }
}

impl JoinLease<'_> {
    pub(super) fn begin(&self, channel: &str) -> Result<()> {
        let mut inner = self
            .registry
            .inner
            .lock()
            .expect("voice registry lock poisoned");
        if !self.owns(&inner) {
            return Err(Error::GatewayDisconnected);
        }
        inner.pending = Some(Pending {
            guild: self.guild.into(),
            channel: channel.into(),
            result: None,
        });
        Ok(())
    }

    pub(super) async fn finish(&self) -> Result<VoiceGrant> {
        loop {
            if let Some(grant) = self.next_result()? {
                return Ok(grant);
            }
            self.signal.notified().await;
        }
    }

    fn next_result(&self) -> Result<Option<VoiceGrant>> {
        let mut inner = self
            .registry
            .inner
            .lock()
            .expect("voice registry lock poisoned");
        if !self.owns(&inner) {
            return Err(Error::GatewayDisconnected);
        }
        let pending = inner
            .pending
            .as_mut()
            .expect("join pending while lease is active");
        let Some(result) = pending.result.take() else {
            return Ok(None);
        };
        inner.pending = None;
        inner.reservations.remove(self.guild);
        let grant = result?;
        inner.grants.insert(self.guild.into(), grant.clone());
        Ok(Some(grant))
    }

    fn owns(&self, inner: &Inner) -> bool {
        inner
            .reservations
            .get(self.guild)
            .is_some_and(|signal| Arc::ptr_eq(signal, &self.signal))
    }
}

impl Drop for JoinLease<'_> {
    fn drop(&mut self) {
        let mut inner = self
            .registry
            .inner
            .lock()
            .expect("voice registry lock poisoned");
        if self.owns(&inner) {
            inner.reservations.remove(self.guild);
            if inner
                .pending
                .as_ref()
                .is_some_and(|pending| pending.guild == self.guild)
            {
                inner.pending = None;
            }
        }
    }
}
