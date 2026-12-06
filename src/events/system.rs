use super::{GuildEvent, PresenceUpdate};
use crate::model::{Channel, User, vec_or_default};
use serde::Deserialize;
use std::fmt;

#[derive(Clone, Debug, Deserialize)]
pub struct Ready {
    #[serde(rename = "v")]
    pub version: Option<u8>,
    pub user: User,
    pub session_id: String,
    pub resume_gateway_url: Option<String>,
    pub shard: Option<[u32; 2]>,
    pub application: Option<ReadyApplication>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub guilds: Vec<GuildEvent>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub private_channels: Vec<Channel>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub sessions: Vec<ClientSession>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub presences: Vec<PresenceUpdate>,
    pub gateway_rollout: Option<GatewayRollout>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReadyApplication {
    pub id: String,
    pub flags: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Resumed {}

#[derive(Clone, Debug, Deserialize)]
pub struct ClientSession {
    pub session_id: String,
    pub status: String,
    pub afk: Option<bool>,
    pub mobile: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GatewayRollout {
    pub game_activity_enabled: bool,
    pub game_activity_epoch: u64,
    pub listening_activity: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RateLimited {
    pub opcode: u8,
    pub retry_after: f64,
    pub meta: Option<RateLimitedMeta>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RateLimitedMeta {
    pub guild_id: Option<String>,
    pub nonce: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ApplicationCommandsUpdate {
    pub application_id: String,
    pub guild_id: Option<String>,
    pub scope_id: Option<String>,
    pub version: String,
}

#[derive(Clone, Deserialize)]
pub struct VoiceServerUpdate {
    pub guild_id: String,
    pub channel_id: Option<String>,
    pub connection_id: String,
    pub endpoint: Option<String>,
    pub token: Option<String>,
    pub p2p: Option<bool>,
    pub e2ee_key: Option<String>,
}

impl fmt::Debug for VoiceServerUpdate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VoiceServerUpdate")
            .field("guild_id", &self.guild_id)
            .field("channel_id", &self.channel_id)
            .field("p2p", &self.p2p)
            .finish_non_exhaustive()
    }
}
