use super::PresenceUpdate;
use crate::{
    gateway::{ChannelMemberCount, GuildCount},
    model::{
        AuditLogEntry, Channel, Emoji, Guild, Member, Role, Sticker, User, VoiceState,
        vec_or_default,
    },
    rest::SoundboardSound,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct GuildEvent {
    #[serde(flatten, deserialize_with = "deserialize_guild")]
    pub guild: Guild,
    pub joined_at: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub channels: Vec<Channel>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub threads: Vec<Channel>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub members: Vec<Member>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub voice_states: Vec<VoiceState>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub presences: Vec<PresenceUpdate>,
    pub visiting: Option<bool>,
    pub unavailable_hidden: Option<bool>,
}

fn deserialize_guild<'de, D: serde::Deserializer<'de>>(source: D) -> Result<Guild, D::Error> {
    let mut fields = serde_json::Map::<String, Value>::deserialize(source)?;
    if !fields.contains_key("id")
        && let Some(id) = fields.get("guild_id").cloned()
    {
        fields.insert("id".into(), id);
    }
    if let Some(Value::Object(properties)) = fields.get("properties").cloned() {
        for (key, value) in properties {
            if !matches!(key.as_str(), "id" | "guild_id") {
                fields.entry(key).or_insert(value);
            }
        }
    }
    serde_json::from_value(Value::Object(fields)).map_err(serde::de::Error::custom)
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildDelete {
    pub id: String,
    pub guild_id: Option<String>,
    pub unavailable: Option<bool>,
    pub unavailable_hidden: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildAuditLogEntry {
    pub guild_id: String,
    #[serde(flatten)]
    pub entry: AuditLogEntry,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildMember {
    pub guild_id: String,
    #[serde(flatten)]
    pub member: Member,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildUser {
    pub guild_id: String,
    pub user: User,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MembersChunk {
    pub guild_id: String,
    pub members: Vec<Member>,
    pub chunk_index: u32,
    pub chunk_count: u32,
    pub not_found: Option<Vec<String>>,
    pub presences: Option<Vec<PresenceUpdate>>,
    pub nonce: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberListUpdate {
    pub guild_id: String,
    pub id: String,
    pub channel_id: Option<String>,
    pub member_count: u64,
    pub online_count: u64,
    pub groups: Option<Vec<MemberListGroup>>,
    pub ops: Option<Vec<MemberListOperation>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberListGroup {
    pub id: String,
    pub count: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberListOperation {
    pub op: String,
    pub range: Option<Vec<i64>>,
    pub items: Option<Vec<MemberListItem>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberListItem {
    pub group: Option<MemberListGroup>,
    pub member: Option<MemberPresence>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberPresence {
    #[serde(flatten)]
    pub member: Member,
    pub presence: Option<PresenceUpdate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RoleEvent {
    pub guild_id: String,
    pub role: Role,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RoleDelete {
    pub guild_id: String,
    pub role_id: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RoleUpdateBulk {
    pub guild_id: String,
    pub roles: Vec<Role>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildEmojisUpdate {
    pub guild_id: String,
    pub emojis: Vec<Emoji>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildStickersUpdate {
    pub guild_id: String,
    pub stickers: Vec<Sticker>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildCountsUpdate {
    pub counts: Vec<GuildCount>,
    pub nonce: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelMemberCountsUpdate {
    pub counts: Vec<ChannelMemberCount>,
    pub nonce: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PassiveUpdates {
    pub guild_id: String,
    pub channels: Option<BTreeMap<String, String>>,
    pub voice_states: Option<Vec<VoiceState>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SoundboardSoundsUpdate {
    pub guild_id: String,
    pub operation: String,
    pub sound_id: String,
    pub version: u64,
    pub sound: Option<SoundboardSound>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SoundboardSoundPlay {
    pub guild_id: String,
    pub channel_id: String,
    pub actor_id: String,
    pub session_id: String,
    pub sound_id: String,
    pub event_id: String,
    pub asset_version: String,
    pub volume: f64,
    pub server_time: u64,
    pub recipient_connection_id: String,
    pub recipient_soundboard_epoch: Option<u64>,
}
