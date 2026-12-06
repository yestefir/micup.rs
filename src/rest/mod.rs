pub use reqwest::Method;

mod attachments;
mod channels;
mod commands;
mod discovery;
pub mod error_codes;
mod expressions;
mod guilds;
mod identity;
mod interactions;
mod invites;
mod members;
mod messages;
mod pagination;
mod rate_limits;
mod rejections;
mod rooms;
mod sounds;
mod threads;
mod transport;
mod webhooks;
pub use attachments::{AttachmentUpload, MessageFile, RefreshedAttachmentUrl};
pub use channels::{
    ChannelEdit, ChannelPosition, CrosspostSource, CrosspostSourceGuild, FollowedChannel,
    FollowerStats, GuildChannelType,
};
pub use discovery::{
    DiscoveryApplication, DiscoveryApplicationEdit, DiscoveryApplicationInput, DiscoveryStatus,
};
pub use expressions::{
    EmojiInput, ExpressionBulkResult, ExpressionFailure, ExpressionKind, ExpressionMetadata,
    ExpressionSourceGuild, Sticker, StickerEdit, StickerInput,
};
pub use guilds::{
    AuditLog, AuditLogChange, AuditLogEntry, AuditLogOptions, AuditLogQuery, AuditLogWebhook,
    GatewayInfo, GuildEdit, GuildListQuery, HoistedRolePosition, MfaMethod, RoleCreate, RoleEdit,
    RolePosition, SessionStartLimit, SudoProof, VanityUrl,
};
pub use identity::UserProfileQuery;
pub use invites::{Invite, InviteCreate};
pub use members::{
    BanOptions, CurrentMemberEdit, GuildBan, MemberEdit, MemberSearch, MemberSearchHit,
    MemberSearchPage, MemberSearchSupplemental, MemberSettings, MemberSort,
};
pub use messages::{
    AuthorType, MessageCursor, MessageForward, MessageSearch, MessageSearchResult, MessageSort,
    Pin, PinsPage, ReactionUsersPage, SortOrder,
};
pub use rooms::*;
pub use sounds::{SoundAudio, SoundboardSound, SoundboardSoundEdit, SoundboardSoundInput};
pub use threads::{
    ArchivedThreadKind, ForumPost, ForumPostData, ForumPostInput, ThreadEdit, ThreadList,
    ThreadSearch, ThreadStart, ThreadType,
};

use crate::{Error, Result};
pub use transport::{RequestOptions, RestClient, RestOptions};
pub use webhooks::{Webhook, WebhookEdit, WebhookExecuteOptions, WebhookMessageEdit};

fn id(value: &str) -> Result<&str> {
    if is_id(value) {
        Ok(value)
    } else {
        Err(Error::Configuration("invalid Micup ID"))
    }
}

fn is_id(value: &str) -> bool {
    crate::model::is_snowflake(value)
}

fn patch_id(value: &crate::model::Patch<String>) -> Result<()> {
    if let crate::model::Patch::Set(value) = value {
        id(value)?;
    }
    Ok(())
}

fn checked_limit(limit: Option<u16>, maximum: u16) -> Result<Option<String>> {
    limit
        .map(|limit| {
            if (1..=maximum).contains(&limit) {
                Ok(limit.to_string())
            } else {
                Err(Error::Configuration("invalid Micup page limit"))
            }
        })
        .transpose()
}

fn query_pairs<'a, const N: usize>(
    entries: [(&'a str, Option<&'a str>); N],
) -> Vec<(&'a str, &'a str)> {
    entries
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .collect()
}

fn valid_timestamp(value: &crate::model::Patch<String>) -> bool {
    match value {
        crate::model::Patch::Set(value) => {
            time::OffsetDateTime::parse(value, &time::format_description::well_known::Rfc3339)
                .is_ok()
        }
        _ => true,
    }
}
