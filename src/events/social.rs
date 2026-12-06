pub use crate::model::CustomStatus;
use crate::model::{User, VoiceState};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct PresenceUpdate {
    pub user: PresenceUser,
    pub guild_id: Option<String>,
    pub status: String,
    pub afk: Option<bool>,
    pub mobile: Option<bool>,
    pub custom_status: Option<CustomStatus>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A presence can carry only the user's ID.
#[derive(Clone, Debug, Deserialize)]
pub struct PresenceUser {
    pub id: String,
    pub username: Option<String>,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub discriminator: Option<String>,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub accent_color: Option<u32>,
    pub mention_flags: Option<u64>,
    pub bot: Option<bool>,
    pub system: Option<bool>,
    pub flags: Option<u64>,
    pub tag_guild_id: Option<String>,
    pub avatar_color: Option<u32>,
    pub banner_color: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PresenceUpdateBulk {
    pub guild_id: String,
    pub presences: Vec<PresenceUpdate>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Relationship {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: u8,
    pub user: Option<User>,
    pub since: Option<String>,
    pub nickname: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RelationshipRemove {
    pub id: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Call {
    pub channel_id: String,
    pub message_id: Option<String>,
    pub region: Option<String>,
    pub ringing: Option<Vec<String>>,
    pub voice_states: Option<Vec<VoiceState>>,
    pub recipients: Option<Vec<String>>,
    pub created_at: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CallDelete {
    pub channel_id: String,
    pub unavailable: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EntranceSoundPlay {
    pub user_id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub sound_id: String,
    pub hash: Option<String>,
    pub url: String,
    pub duration_ms: Option<u64>,
    pub content_type: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
