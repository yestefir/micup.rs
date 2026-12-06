use crate::{
    Error, Result,
    model::{
        ForumEmoji, ForumTag, Patch, PermissionOverwrite, auto_archive_duration, channel_type,
        limits,
    },
    rest::{guilds::name_length, id, patch_id},
};
use serde::{Serialize, Serializer};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
#[repr(u16)]
pub enum GuildChannelType {
    Text = channel_type::GUILD_TEXT,
    Voice = channel_type::GUILD_VOICE,
    Category = channel_type::GUILD_CATEGORY,
    Announcement = channel_type::GUILD_ANNOUNCEMENT,
    Forum = channel_type::GUILD_FORUM,
    Media = channel_type::GUILD_MEDIA,
    Link = channel_type::GUILD_LINK,
}

impl Serialize for GuildChannelType {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_u16(*self as u16)
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ChannelEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<GuildChannelType>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub topic: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub url: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub parent_id: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_connection_limit: Option<u16>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub rtc_region: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtc_p2p: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_overwrites: Option<Vec<PermissionOverwrite>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nsfw: Option<bool>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub nsfw_override: Patch<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_warning_level: Option<u8>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub content_warning_text: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_user: Option<u16>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub archived: Patch<bool>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub locked: Patch<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_archive_duration: Option<u16>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_auto_archive_duration: Patch<u16>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_thread_rate_limit_per_user: Patch<u16>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_sort_order: Patch<u8>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_forum_layout: Patch<u8>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_tag_setting: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available_tags: Option<Vec<ForumTag>>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_reaction_emoji: Patch<ForumEmoji>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
}

pub(super) fn validate_overwrite(overwrite: &PermissionOverwrite) -> Result<()> {
    id(&overwrite.id)?;
    if overwrite.kind > crate::model::constants::overwrite::MEMBER {
        return Err(Error::Configuration(
            "invalid Micup permission overwrite type",
        ));
    }
    Ok(())
}

pub(super) fn validate_channel(channel: &ChannelEdit) -> Result<()> {
    patch_id(&channel.parent_id)?;
    if channel
        .name
        .as_deref()
        .is_some_and(|name| !name_length(name, limits::CHANNEL_NAME))
        || matches!(&channel.topic, Patch::Set(topic) if !name_length(topic, limits::FORUM_TOPIC))
        || channel
            .bitrate
            .is_some_and(|rate| !(8000..=384_000).contains(&rate))
        || channel.user_limit.is_some_and(|limit| limit > 99)
        || channel.content_warning_level.is_some_and(|level| level > 1)
        || matches!(&channel.content_warning_text, Patch::Set(text) if text.chars().count() > 200)
        || !valid_archive_duration(channel.auto_archive_duration)
        || matches!(&channel.default_auto_archive_duration, Patch::Set(value) if !valid_archive_duration(Some(*value)))
        || !valid_slowmode(channel.rate_limit_per_user)
        || matches!(&channel.default_thread_rate_limit_per_user, Patch::Set(value) if !valid_slowmode(Some(*value)))
    {
        return Err(Error::Configuration("invalid Micup channel settings"));
    }
    if let Some(overwrites) = &channel.permission_overwrites {
        for overwrite in overwrites {
            validate_overwrite(overwrite)?;
        }
    }
    if let Some(tags) = &channel.available_tags {
        if tags.len() > limits::FORUM_TAGS {
            return Err(Error::Configuration("too many Micup forum tags"));
        }
        let mut names = HashSet::with_capacity(tags.len());
        for tag in tags {
            if !name_length(&tag.name, limits::FORUM_TAG_NAME) || !names.insert(&tag.name) {
                return Err(Error::Configuration("invalid Micup forum tag name"));
            }
            if let Some(tag_id) = &tag.id {
                id(tag_id)?;
            }
            validate_forum_emoji(&tag.emoji)?;
        }
    }
    if let Patch::Set(emoji) = &channel.default_reaction_emoji {
        validate_forum_emoji(emoji)?;
    }
    Ok(())
}

pub(in crate::rest) fn validate_forum_emoji(emoji: &ForumEmoji) -> Result<()> {
    if emoji.emoji_id.is_some() && emoji.emoji_name.is_some()
        || emoji
            .emoji_name
            .as_deref()
            .is_some_and(|name| !name_length(name, 64))
    {
        return Err(Error::Configuration("invalid Micup forum emoji"));
    }
    if let Some(emoji) = &emoji.emoji_id {
        id(emoji)?;
    }
    Ok(())
}

pub(in crate::rest) fn valid_archive_duration(duration: Option<u16>) -> bool {
    use auto_archive_duration::{DAY, HOUR, THREE_DAYS, WEEK};
    duration.is_none_or(|duration| matches!(duration, HOUR | DAY | THREE_DAYS | WEEK))
}

pub(in crate::rest) fn valid_slowmode(seconds: Option<u16>) -> bool {
    seconds.is_none_or(|seconds| seconds <= limits::SLOWMODE_SECONDS)
}
