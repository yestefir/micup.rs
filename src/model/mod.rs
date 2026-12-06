mod accounts;
mod audit;
pub mod audit_action;
mod command_validation;
mod commands;
pub mod components;
pub mod constants;
pub mod embeds;
mod flags;
pub mod format;
mod guilds;
mod interaction_options;
mod interactions;
pub mod limits;
pub mod locale;
mod media;
mod mentions;
mod messages;
mod patch;
mod permissions;
mod presence;
mod sticker;

pub use accounts::{
    Application, Member, MutualGuild, ProfileBadge, ProfileDetails, PublicApplication, User,
    UserProfile,
};
pub use audit::{AuditLog, AuditLogChange, AuditLogEntry, AuditLogOptions, AuditLogWebhook};
pub(crate) use command_validation::validate_command;
pub use commands::{
    ChoiceValue, Command, CommandChoice, CommandDefinition, CommandEdit, CommandOption,
    CommandOptionKind,
};
pub use flags::{
    AttachmentFlags, ChannelFlags, MemberProfileFlags, MessageFlags, SystemChannelFlags,
    ThreadMemberFlags, UserFlags,
};
pub use guilds::{
    Channel, ForumEmoji, ForumTag, Guild, PermissionOverwrite, Role, RoleColors, ThreadMember,
    ThreadMetadata, VoiceState, auto_archive_duration, channel_type, forum_layout,
    forum_sort_order, forum_tag_match, guild_feature,
};
pub use interactions::{
    Interaction, InteractionData, InteractionGuild, InteractionOption, Modal, Resolved,
};
pub use media::{ImageFormat, ImageOptions, Media, image_data, invite_url};
pub use mentions::{AllowedMentions, MentionKind};
pub use messages::{
    AttachmentReference, ChannelMention, Emoji, Message, MessageAttachment, MessageBody,
    MessageCall, MessageNonce, MessageReaction, MessageReference, MessageSnapshot,
    MessageSnapshotContent, ReceivedMessageReference, UploadedAttachment, message_reference_type,
    message_type,
};
pub use patch::Patch;
pub use permissions::{Permissions, compute_permissions};
pub use presence::{CustomStatus, Presence, PresenceStatus};
pub use sticker::Sticker;

use serde::{Deserialize, Deserializer};

pub(crate) fn is_snowflake(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub(crate) fn vec_or_default<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    value: D,
) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(value)?.unwrap_or_default())
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ready {
    pub session_id: String,
    pub user: User,
}
