mod grant;
mod registry;

pub use grant::VoiceGrant;
pub(super) use registry::VoiceRegistry;

use super::{GatewaySender, OP_VOICE_STATE_UPDATE, Session, ShardManager};
use crate::{Error, Result, model::Permissions};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::time::timeout;

const JOIN_TIMEOUT: Duration = Duration::from_secs(12);
const JOIN_PERMISSIONS: Permissions = Permissions::VIEW_CHANNEL.union(Permissions::CONNECT);

#[derive(Clone, Copy, Debug, Default)]
pub struct VoiceJoinOptions {
    pub self_mute: bool,
    pub self_deaf: bool,
}

#[derive(Clone, Debug)]
pub enum VoiceEvent {
    GrantRotated {
        grant: VoiceGrant,
        previous_connection_id: String,
    },
    Lost {
        guild_id: String,
        channel_id: String,
        connection_id: String,
    },
    Empty {
        guild_id: String,
        channel_id: String,
    },
}

impl Session {
    pub async fn join_voice(
        &self,
        guild: &str,
        channel: &str,
        options: VoiceJoinOptions,
    ) -> Result<VoiceGrant> {
        self.sender()?.join_voice(guild, channel, options).await
    }

    pub fn voice_grant(&self, guild: &str) -> Option<VoiceGrant> {
        self.sender().ok()?.voice_grant(guild)
    }

    pub async fn update_voice_state(&self, guild: &str, options: VoiceJoinOptions) -> Result<()> {
        self.sender()?.update_voice_state(guild, options).await
    }

    pub async fn leave_voice(&self, guild: &str, connection_id: &str) -> Result<()> {
        self.sender()?.leave_voice(guild, connection_id).await
    }
}

impl ShardManager {
    pub async fn join_voice(
        &self,
        guild: &str,
        channel: &str,
        options: VoiceJoinOptions,
    ) -> Result<VoiceGrant> {
        self.for_guild(guild)?
            .join_voice(guild, channel, options)
            .await
    }

    pub fn voice_grant(&self, guild: &str) -> Result<Option<VoiceGrant>> {
        Ok(self.for_guild(guild)?.voice_grant(guild))
    }

    pub async fn update_voice_state(&self, guild: &str, options: VoiceJoinOptions) -> Result<()> {
        self.for_guild(guild)?
            .update_voice_state(guild, options)
            .await
    }

    pub async fn leave_voice(&self, guild: &str, connection_id: &str) -> Result<()> {
        self.for_guild(guild)?
            .leave_voice(guild, connection_id)
            .await
    }
}

impl GatewaySender {
    /// Joins a voice channel and waits for Micup's matching credential.
    pub async fn join_voice(
        &self,
        guild: &str,
        channel: &str,
        options: VoiceJoinOptions,
    ) -> Result<VoiceGrant> {
        if !valid_id(guild) || !valid_id(channel) {
            return Err(Error::Configuration(
                "invalid Micup voice guild or channel ID",
            ));
        }
        if self
            .voice
            .state
            .bot_permissions(guild, Some(channel))
            .is_some_and(|permissions| !permissions.contains(JOIN_PERMISSIONS))
        {
            return Err(Error::VoicePermission);
        }
        let lease = self.voice.reserve(guild)?;
        timeout(JOIN_TIMEOUT, async {
            let _turn = self.voice.join_order.lock().await;
            lease.begin(channel)?;
            self.send(
                OP_VOICE_STATE_UPDATE,
                voice_payload(guild, channel, None, options),
            )
            .await?;
            lease.finish().await
        })
        .await
        .map_err(|_| Error::VoiceJoinTimedOut)?
    }

    pub fn voice_grant(&self, guild: &str) -> Option<VoiceGrant> {
        self.voice.grant(guild)
    }

    pub async fn update_voice_state(&self, guild: &str, options: VoiceJoinOptions) -> Result<()> {
        let grant = self.voice.grant(guild).ok_or(Error::VoiceNotConnected)?;
        self.send(
            OP_VOICE_STATE_UPDATE,
            voice_payload(
                guild,
                &grant.channel_id,
                Some(&grant.connection_id),
                options,
            ),
        )
        .await
    }

    /// Leaves only when `connection_id` still matches the current grant.
    pub async fn leave_voice(&self, guild: &str, connection_id: &str) -> Result<()> {
        let Some(grant) = self
            .voice
            .grant(guild)
            .filter(|grant| grant.connection_id == connection_id)
        else {
            return Ok(());
        };
        self.send(
            OP_VOICE_STATE_UPDATE,
            json!({
                "guild_id": guild, "channel_id": null, "connection_id": connection_id
            }),
        )
        .await?;
        self.voice.retire(&grant);
        Ok(())
    }
}

fn voice_payload(
    guild: &str,
    channel: &str,
    connection: Option<&str>,
    options: VoiceJoinOptions,
) -> Value {
    let mut payload = json!({
        "guild_id": guild, "channel_id": channel, "self_mute": options.self_mute,
        "self_deaf": options.self_deaf, "self_video": false, "self_stream": false,
    });
    if let Some(connection) = connection {
        payload["connection_id"] = json!(connection);
    }
    payload
}

fn valid_id(value: &str) -> bool {
    value.len() <= 20 && crate::model::is_snowflake(value)
}
