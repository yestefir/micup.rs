pub mod channel_type;
mod channels;
mod forum_options;
pub mod guild_feature;
mod roles;

pub use channels::{Channel, ForumEmoji, ForumTag, ThreadMember, ThreadMetadata};
pub use forum_options::{auto_archive_duration, forum_layout, forum_sort_order, forum_tag_match};
pub use roles::{PermissionOverwrite, Role, RoleColors};

use super::{Emoji, Member, Permissions, Sticker, vec_or_default};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Guild {
    pub id: String,
    pub name: Option<String>,
    pub owner_id: Option<String>,
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub splash: Option<String>,
    #[serde(default)]
    pub unavailable: bool,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub features: Vec<String>,
    pub afk_channel_id: Option<String>,
    pub afk_timeout: Option<u32>,
    pub system_channel_id: Option<String>,
    pub system_channel_flags: Option<u64>,
    pub rules_channel_id: Option<String>,
    pub vanity_url_code: Option<String>,
    pub verification_level: Option<u8>,
    pub mfa_level: Option<u8>,
    pub nsfw: Option<bool>,
    pub nsfw_level: Option<u8>,
    pub explicit_content_filter: Option<u8>,
    pub default_message_notifications: Option<u8>,
    pub premium_tier: Option<u8>,
    pub premium_subscription_count: Option<u64>,
    pub member_count: Option<u64>,
    pub online_count: Option<u64>,
    pub embed_splash: Option<String>,
    pub splash_card_alignment: Option<u8>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub badge_ids: Vec<String>,
    pub content_warning_level: Option<u8>,
    pub content_warning_text: Option<String>,
    pub disabled_operations: Option<u64>,
    pub message_history_cutoff: Option<String>,
    pub permissions: Option<Permissions>,
    pub approximate_member_count: Option<u64>,
    pub approximate_presence_count: Option<u64>,
    pub guild_tag: Option<String>,
    pub guild_tag_badge: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub roles: Vec<Role>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub emojis: Vec<Emoji>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub stickers: Vec<Sticker>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Guild {
    /// Returns the recognized and unknown system-channel flag bits when present.
    pub fn system_channel_flags(&self) -> Option<super::SystemChannelFlags> {
        self.system_channel_flags
            .map(super::SystemChannelFlags::from_bits_retain)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct VoiceState {
    pub user_id: String,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub connection_id: Option<String>,
    pub session_id: Option<String>,
    pub member: Option<Member>,
    pub mute: Option<bool>,
    pub deaf: Option<bool>,
    pub self_mute: Option<bool>,
    pub self_deaf: Option<bool>,
    pub self_video: Option<bool>,
    pub self_stream: Option<bool>,
    pub suppress: Option<bool>,
    pub is_mobile: Option<bool>,
    pub e2ee_capable: Option<bool>,
    pub p2p: Option<bool>,
    pub version: Option<u64>,
    pub soundboard_epoch: Option<u64>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub viewer_stream_keys: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
