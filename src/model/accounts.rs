use super::{Permissions, vec_or_default};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub discriminator: Option<String>,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub accent_color: Option<u32>,
    pub mention_flags: Option<u64>,
    #[serde(default)]
    pub bot: bool,
    #[serde(default)]
    pub system: bool,
    pub flags: Option<u64>,
    pub tag_guild_id: Option<String>,
    pub avatar_color: Option<u32>,
    pub banner_color: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl User {
    /// Returns the recognized and unknown user flag bits when the server sent flags.
    pub fn user_flags(&self) -> Option<super::UserFlags> {
        self.flags.map(super::UserFlags::from_bits_retain)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    pub flags: Option<u64>,
    pub owner: Option<User>,
    pub bot_public: Option<bool>,
    pub bot_require_code_grant: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Application {
    pub fn message_content_enabled(&self) -> Option<bool> {
        self.flags.map(|flags| flags & ((1 << 18) | (1 << 19)) != 0)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct PublicApplication {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub scopes: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub redirect_uris: Vec<String>,
    pub bot_public: bool,
    pub bot: Option<User>,
    pub current_user: Option<User>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct UserProfile {
    pub user: User,
    #[serde(rename = "user_profile")]
    pub profile: Option<ProfileDetails>,
    pub guild_member: Option<Member>,
    pub guild_member_profile: Option<ProfileDetails>,
    pub premium_type: Option<u8>,
    pub premium_since: Option<String>,
    #[serde(
        rename = "profile_badges",
        default,
        deserialize_with = "vec_or_default"
    )]
    pub badges: Vec<ProfileBadge>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mutual_friends: Vec<User>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mutual_guilds: Vec<MutualGuild>,
    pub timezone_offset: Option<i32>,
    #[serde(rename = "profile_limited", default)]
    pub limited: bool,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProfileDetails {
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub banner: Option<String>,
    pub banner_color: Option<u32>,
    pub accent_color: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ProfileBadge {
    pub key: String,
    pub kind: String,
    pub label: String,
    pub asset: Option<String>,
    pub asset_url: Option<String>,
    pub aspect_ratio: Option<f64>,
    pub caption: Option<String>,
    pub href: Option<String>,
    pub count: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MutualGuild {
    pub id: String,
    pub nick: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Member {
    pub guild_id: Option<String>,
    pub user: Option<User>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub roles: Vec<String>,
    pub nick: Option<String>,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub accent_color: Option<u32>,
    pub joined_at: Option<String>,
    pub mute: Option<bool>,
    pub deaf: Option<bool>,
    pub flags: Option<u64>,
    pub profile_flags: Option<u64>,
    pub mention_flags: Option<u64>,
    pub communication_disabled_until: Option<String>,
    pub permissions: Option<Permissions>,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub timeout_reason: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Member {
    /// Returns the recognized and unknown profile flag bits when the server sent them.
    pub fn profile_flags(&self) -> Option<super::MemberProfileFlags> {
        self.profile_flags
            .map(super::MemberProfileFlags::from_bits_retain)
    }
}
