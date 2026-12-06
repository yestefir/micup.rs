use super::channel_type;
use crate::model::{Member, PermissionOverwrite, Permissions, User, vec_or_default};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Channel {
    pub id: String,
    pub guild_id: Option<String>,
    pub parent_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    pub name: Option<String>,
    pub position: Option<i64>,
    pub topic: Option<String>,
    pub url: Option<String>,
    pub icon: Option<String>,
    pub owner_id: Option<String>,
    pub bitrate: Option<u32>,
    pub user_limit: Option<u16>,
    pub voice_connection_limit: Option<u16>,
    pub rtc_region: Option<String>,
    pub rtc_p2p: Option<bool>,
    pub nsfw: Option<bool>,
    pub nsfw_override: Option<bool>,
    pub content_warning_level: Option<u8>,
    pub content_warning_text: Option<String>,
    pub rate_limit_per_user: Option<u16>,
    pub last_message_id: Option<String>,
    pub last_pin_timestamp: Option<String>,
    pub permissions: Option<Permissions>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub recipients: Vec<User>,
    pub nicks: Option<BTreeMap<String, String>>,
    pub flags: Option<u64>,
    pub thread_metadata: Option<ThreadMetadata>,
    pub message_count: Option<u64>,
    pub total_message_sent: Option<u64>,
    pub member_count: Option<u64>,
    pub member: Option<ThreadMember>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub applied_tags: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub member_ids_preview: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub available_tags: Vec<ForumTag>,
    pub default_reaction_emoji: Option<ForumEmoji>,
    pub default_auto_archive_duration: Option<u16>,
    pub default_thread_rate_limit_per_user: Option<u16>,
    pub default_sort_order: Option<u8>,
    pub default_forum_layout: Option<u8>,
    pub default_tag_setting: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub permission_overwrites: Vec<PermissionOverwrite>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadMetadata {
    pub archived: bool,
    pub auto_archive_duration: u16,
    pub archive_timestamp: Option<String>,
    pub locked: Option<bool>,
    pub invitable: Option<bool>,
    pub create_timestamp: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadMember {
    pub id: Option<String>,
    pub user_id: Option<String>,
    pub guild_id: Option<String>,
    pub join_timestamp: Option<String>,
    pub flags: Option<u64>,
    pub muted: Option<bool>,
    pub member: Option<Member>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ForumTag {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub moderated: bool,
    #[serde(flatten)]
    pub emoji: ForumEmoji,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ForumEmoji {
    pub emoji_id: Option<String>,
    pub emoji_name: Option<String>,
}

impl Channel {
    pub fn is_thread(&self) -> bool {
        matches!(
            self.kind,
            Some(channel_type::ANNOUNCEMENT_THREAD..=channel_type::PRIVATE_THREAD)
        )
    }
}
