use super::{PermissionOverwrite, Role};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::collections::HashMap;

bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
    pub struct Permissions: u64 {
        const CREATE_INSTANT_INVITE = 1 << 0;
        const KICK_MEMBERS = 1 << 1;
        const BAN_MEMBERS = 1 << 2;
        const ADMINISTRATOR = 1 << 3;
        const MANAGE_CHANNELS = 1 << 4;
        const MANAGE_GUILD = 1 << 5;
        const ADD_REACTIONS = 1 << 6;
        const VIEW_AUDIT_LOG = 1 << 7;
        const PRIORITY_SPEAKER = 1 << 8;
        const STREAM = 1 << 9;
        const VIEW_CHANNEL = 1 << 10;
        const SEND_MESSAGES = 1 << 11;
        const SEND_TTS_MESSAGES = 1 << 12;
        const MANAGE_MESSAGES = 1 << 13;
        const EMBED_LINKS = 1 << 14;
        const ATTACH_FILES = 1 << 15;
        const READ_MESSAGE_HISTORY = 1 << 16;
        const MENTION_EVERYONE = 1 << 17;
        const USE_EXTERNAL_EMOJIS = 1 << 18;
        const CONNECT = 1 << 20;
        const SPEAK = 1 << 21;
        const MUTE_MEMBERS = 1 << 22;
        const DEAFEN_MEMBERS = 1 << 23;
        const MOVE_MEMBERS = 1 << 24;
        const USE_VAD = 1 << 25;
        const CHANGE_NICKNAME = 1 << 26;
        const MANAGE_NICKNAMES = 1 << 27;
        const MANAGE_ROLES = 1 << 28;
        const MANAGE_WEBHOOKS = 1 << 29;
        const MANAGE_EXPRESSIONS = 1 << 30;
        const MANAGE_THREADS = 1 << 34;
        const CREATE_PUBLIC_THREADS = 1 << 35;
        const CREATE_PRIVATE_THREADS = 1 << 36;
        const USE_EXTERNAL_STICKERS = 1 << 37;
        const SEND_MESSAGES_IN_THREADS = 1 << 38;
        const MODERATE_MEMBERS = 1 << 40;
        const CREATE_EXPRESSIONS = 1 << 43;
        const PIN_MESSAGES = 1 << 51;
        const BYPASS_SLOWMODE = 1 << 52;
        const UPDATE_RTC_REGION = 1 << 53;
        const VIEW_CHANNEL_MEMBERS = 1 << 54;
        const MANAGE_ROOM_STAGE = 1 << 62;
        const _ = u64::MAX;
    }
}

impl Permissions {
    pub const ALL: Self = Self::from_bits_retain(i64::MAX as u64);
    pub const ELEVATED: Self = Self::KICK_MEMBERS
        .union(Self::BAN_MEMBERS)
        .union(Self::ADMINISTRATOR)
        .union(Self::MANAGE_CHANNELS)
        .union(Self::MANAGE_GUILD)
        .union(Self::MANAGE_MESSAGES)
        .union(Self::MANAGE_ROLES)
        .union(Self::MANAGE_WEBHOOKS)
        .union(Self::MODERATE_MEMBERS)
        .union(Self::MANAGE_THREADS);

    pub fn parse_name(name: &str) -> Option<Self> {
        Self::from_name(&name.trim().to_ascii_uppercase())
    }

    pub fn names(self) -> impl Iterator<Item = &'static str> {
        self.iter_names().map(|(name, _)| name)
    }

    pub fn missing(self, required: Self) -> Self {
        if self.contains(Self::ADMINISTRATOR) {
            Self::empty()
        } else {
            required - self
        }
    }
}

impl Serialize for Permissions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.bits())
    }
}

impl<'de> Deserialize<'de> for Permissions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Mask {
            Number(u64),
            Decimal(String),
        }
        let bits = match Mask::deserialize(deserializer)? {
            Mask::Number(bits) => bits,
            Mask::Decimal(bits) if super::is_snowflake(&bits) => {
                bits.parse().map_err(de::Error::custom)?
            }
            Mask::Decimal(_) => return Err(de::Error::custom("invalid Micup permission mask")),
        };
        Ok(Self::from_bits_retain(bits))
    }
}

/// Applies Micup's everyone, role, and member overrides in protocol order.
pub fn compute_permissions(
    guild_id: &str,
    owner_id: Option<&str>,
    user_id: &str,
    roles: &HashMap<String, Role>,
    member_roles: &[String],
    overwrites: &[PermissionOverwrite],
) -> Permissions {
    if !user_id.is_empty() && owner_id == Some(user_id) {
        return Permissions::ALL;
    }
    let mut permissions = roles
        .get(guild_id)
        .map_or_else(Permissions::empty, |role| role.permissions);
    permissions |= member_roles
        .iter()
        .filter_map(|id| roles.get(id))
        .fold(Permissions::empty(), |permissions, role| {
            permissions | role.permissions
        });
    if permissions.contains(Permissions::ADMINISTRATOR) {
        return Permissions::ALL;
    }
    if let Some(overwrite) = overwrites.iter().find(|overwrite| {
        overwrite.kind == super::constants::overwrite::ROLE && overwrite.id == guild_id
    }) {
        permissions = (permissions - overwrite.deny) | overwrite.allow;
    }
    let mut allow = Permissions::empty();
    let mut deny = Permissions::empty();
    for overwrite in overwrites.iter().filter(|overwrite| {
        overwrite.kind == super::constants::overwrite::ROLE
            && overwrite.id != guild_id
            && member_roles.contains(&overwrite.id)
    }) {
        allow |= overwrite.allow;
        deny |= overwrite.deny;
    }
    permissions = (permissions - deny) | allow;
    if let Some(overwrite) = overwrites.iter().find(|overwrite| {
        overwrite.kind == super::constants::overwrite::MEMBER && overwrite.id == user_id
    }) {
        permissions = (permissions - overwrite.deny) | overwrite.allow;
    }
    permissions
}
