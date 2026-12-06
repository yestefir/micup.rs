//! Snowflake timestamps and Micup message formatting.

use super::{
    AttachmentFlags, Channel, Emoji, Guild, Member, Message, MessageAttachment, MessageFlags, Role,
    User, channel_type, is_snowflake, message_reference_type, message_type,
};
use crate::{Error, Result};
use std::{borrow::Cow, cmp::Ordering};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub const SNOWFLAKE_EPOCH_MILLIS: i64 = 1_420_070_400_000;
const SNOWFLAKE_TIMESTAMP_SHIFT: u32 = 22;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimestampStyle {
    ShortTime,
    LongTime,
    ShortDate,
    LongDate,
    ShortDateTime,
    LongDateTime,
    Relative,
}

impl TimestampStyle {
    pub const fn code(self) -> char {
        match self {
            Self::ShortTime => 't',
            Self::LongTime => 'T',
            Self::ShortDate => 'd',
            Self::LongDate => 'D',
            Self::ShortDateTime => 'f',
            Self::LongDateTime => 'F',
            Self::Relative => 'R',
        }
    }
}

pub fn parse_snowflake(id: &str) -> Result<u64> {
    let invalid =
        || Error::Configuration("a Micup snowflake must be a canonical decimal string below 2^63");
    if id.len() > 19 || (id.len() > 1 && id.starts_with('0')) || !is_snowflake(id) {
        return Err(invalid());
    }
    id.parse::<i64>().map(|id| id as u64).map_err(|_| invalid())
}

pub fn snowflake_time(id: &str) -> Result<OffsetDateTime> {
    let since_epoch = parse_snowflake(id)? >> SNOWFLAKE_TIMESTAMP_SHIFT;
    let milliseconds = i128::from(SNOWFLAKE_EPOCH_MILLIS) + i128::from(since_epoch);
    OffsetDateTime::from_unix_timestamp_nanos(milliseconds * 1_000_000)
        .map_err(|_| Error::Configuration("Micup snowflake timestamp is out of range"))
}

pub fn snowflake_at(at: OffsetDateTime) -> Result<String> {
    let elapsed = (at.unix_timestamp_nanos().div_euclid(1_000_000)
        - i128::from(SNOWFLAKE_EPOCH_MILLIS))
    .max(0);
    let elapsed = u64::try_from(elapsed)
        .ok()
        .filter(|elapsed| *elapsed <= (i64::MAX as u64 >> SNOWFLAKE_TIMESTAMP_SHIFT))
        .ok_or(Error::Configuration(
            "timestamp exceeds the Micup snowflake range",
        ))?;
    Ok((elapsed << SNOWFLAKE_TIMESTAMP_SHIFT).to_string())
}

/// Compares canonical decimal snowflake strings by numeric order.
pub fn compare_snowflakes(left: &str, right: &str) -> Ordering {
    left.len().cmp(&right.len()).then_with(|| left.cmp(right))
}

pub fn mention_user(id: &str) -> String {
    format!("<@{id}>")
}
pub fn mention_role(id: &str) -> String {
    format!("<@&{id}>")
}
pub fn mention_channel(id: &str) -> String {
    format!("<#{id}>")
}

pub fn format_timestamp(at: OffsetDateTime, style: Option<TimestampStyle>) -> String {
    let seconds = at.unix_timestamp();
    style.map_or_else(
        || format!("<t:{seconds}>"),
        |style| format!("<t:{seconds}:{}>", style.code()),
    )
}

pub fn escape_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(
            character,
            '\\' | '*' | '_' | '~' | '`' | '|' | '>' | '<' | '[' | ']' | '#'
        ) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

impl Emoji {
    pub fn markup(&self) -> Cow<'_, str> {
        let Some(id) = self.id.as_deref().filter(|id| !id.is_empty()) else {
            return Cow::Borrowed(&self.name);
        };
        let animated = if self.animated { "a" } else { "" };
        Cow::Owned(format!("<{animated}:{}:{id}>", self.name))
    }
}

impl User {
    pub fn mention(&self) -> String {
        mention_user(&self.id)
    }

    pub fn display_name(&self) -> &str {
        self.global_name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or(&self.username)
    }

    pub fn tag(&self) -> Cow<'_, str> {
        match self.discriminator.as_deref() {
            Some(value) if !matches!(value, "" | "0" | "0000") => {
                Cow::Owned(format!("{}#{value}", self.username))
            }
            _ => Cow::Borrowed(&self.username),
        }
    }
}

impl Member {
    pub fn display_name(&self) -> Option<&str> {
        self.nick
            .as_deref()
            .filter(|name| !name.is_empty())
            .or_else(|| self.user.as_ref().map(User::display_name))
    }

    pub fn is_timed_out(&self, now: OffsetDateTime) -> bool {
        self.communication_disabled_until
            .as_deref()
            .and_then(|time| OffsetDateTime::parse(time, &Rfc3339).ok())
            .is_some_and(|until| until > now)
    }
}

impl Role {
    pub fn mention(&self) -> String {
        mention_role(&self.id)
    }
}

impl Channel {
    pub fn mention(&self) -> String {
        mention_channel(&self.id)
    }
    pub fn is_text(&self) -> bool {
        matches!(
            self.kind,
            Some(channel_type::GUILD_TEXT | channel_type::GUILD_ANNOUNCEMENT)
        ) || self.is_thread()
    }
    pub fn is_voice(&self) -> bool {
        self.kind == Some(channel_type::GUILD_VOICE)
    }
    pub fn is_dm(&self) -> bool {
        matches!(self.kind, Some(channel_type::DM | channel_type::GROUP_DM))
    }
    pub fn is_category(&self) -> bool {
        self.kind == Some(channel_type::GUILD_CATEGORY)
    }
    pub fn is_forum(&self) -> bool {
        matches!(
            self.kind,
            Some(channel_type::GUILD_FORUM | channel_type::GUILD_MEDIA)
        )
    }
}

impl Message {
    pub fn created_at(&self) -> Result<OffsetDateTime> {
        snowflake_time(&self.id)
    }
    pub fn has_flag(&self, flag: u64) -> bool {
        (self.flags & flag) == flag
    }

    pub fn is_ephemeral(&self) -> bool {
        self.has_flag(MessageFlags::EPHEMERAL.bits())
    }

    pub fn is_reply(&self) -> bool {
        self.kind == Some(message_type::REPLY)
    }

    pub fn is_forwarded(&self) -> bool {
        self.message_reference
            .as_ref()
            .and_then(|reference| reference.kind)
            == Some(message_reference_type::FORWARD)
    }

    pub fn is_webhook_message(&self) -> bool {
        self.webhook_id.as_deref().is_some_and(|id| !id.is_empty())
    }
    pub fn mentions_user(&self, user_id: &str) -> bool {
        self.mentions.iter().any(|user| user.id == user_id)
    }
}

impl MessageAttachment {
    pub fn is_spoiler(&self) -> bool {
        AttachmentFlags::from_bits_retain(self.flags.unwrap_or_default())
            .contains(AttachmentFlags::SPOILER)
    }
}

impl Guild {
    pub fn has_feature(&self, feature: &str) -> bool {
        self.features.iter().any(|item| item == feature)
    }
}
