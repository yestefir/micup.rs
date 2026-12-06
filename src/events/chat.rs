use super::PresenceUpdate;
use crate::model::{
    Channel, ChannelMention, Emoji, Member, Message, MessageAttachment, MessageCall, MessageNonce,
    MessageReaction, MessageSnapshot, Patch, ReceivedMessageReference, Sticker, ThreadMember, User,
    embeds::Embed,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct MessageCreate {
    #[serde(flatten)]
    pub message: Message,
    pub channel_type: Option<u16>,
    pub mention_here: Option<bool>,
    pub nicks: Option<BTreeMap<String, String>>,
}

/// `MESSAGE_UPDATE` may contain only its IDs and the fields affected by the update.
#[derive(Clone, Debug, Deserialize)]
pub struct MessageUpdate {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub author: Option<User>,
    pub member: Option<Member>,
    pub content: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    pub channel_type: Option<u16>,
    pub flags: Option<u64>,
    pub timestamp: Option<String>,
    #[serde(default)]
    pub edited_timestamp: Patch<String>,
    pub pinned: Option<bool>,
    pub tts: Option<bool>,
    pub webhook_id: Option<String>,
    pub mention_here: Option<bool>,
    pub mention_everyone: Option<bool>,
    pub mentions: Option<Vec<User>>,
    pub mention_roles: Option<Vec<String>>,
    pub mention_channels: Option<Vec<ChannelMention>>,
    pub users: Option<Vec<User>>,
    pub nicks: Option<BTreeMap<String, String>>,
    pub embeds: Option<Vec<Embed>>,
    pub attachments: Option<Vec<MessageAttachment>>,
    pub reactions: Option<Vec<MessageReaction>>,
    pub components: Option<Vec<Value>>,
    pub stickers: Option<Vec<Sticker>>,
    pub nonce: Option<MessageNonce>,
    #[serde(default)]
    pub message_reference: Patch<ReceivedMessageReference>,
    #[serde(default)]
    pub referenced_message: Patch<Box<Message>>,
    pub message_snapshots: Option<Vec<MessageSnapshot>>,
    #[serde(default)]
    pub call: Patch<MessageCall>,
    #[serde(default)]
    pub thread: Patch<Channel>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageDelete {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub content: Option<String>,
    pub author_id: Option<String>,
    pub member: Option<Member>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageDeleteBulk {
    pub ids: Vec<String>,
    pub channel_id: String,
    pub guild_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionTarget {
    pub channel_id: String,
    pub message_id: String,
    pub guild_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionEvent {
    #[serde(flatten)]
    pub target: ReactionTarget,
    #[serde(flatten)]
    pub reaction: ReactionAddition,
    pub burst: Option<bool>,
    #[serde(rename = "type")]
    pub kind: Option<u8>,
    pub session_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionAddition {
    pub user_id: String,
    pub emoji: Emoji,
    pub member: Option<Member>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionAddMany {
    #[serde(flatten)]
    pub target: ReactionTarget,
    pub reactions: Vec<ReactionAddition>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionRemoveEmoji {
    #[serde(flatten)]
    pub target: ReactionTarget,
    pub emoji: Emoji,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelUpdateBulk {
    pub guild_id: Option<String>,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelPinsUpdate {
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub last_pin_timestamp: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelRecipient {
    pub channel_id: String,
    pub user: User,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadCreate {
    #[serde(flatten)]
    pub channel: Channel,
    pub newly_created: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadDelete {
    pub id: String,
    pub guild_id: String,
    pub parent_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: u16,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadListSync {
    pub guild_id: String,
    pub channel_ids: Option<Vec<String>>,
    pub threads: Vec<Channel>,
    pub members: Option<Vec<ThreadMember>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadMemberPresence {
    #[serde(flatten)]
    pub member: ThreadMember,
    pub presence: Option<PresenceUpdate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadMembersUpdate {
    pub id: String,
    pub guild_id: String,
    pub member_count: u64,
    pub added_members: Option<Vec<ThreadMemberPresence>>,
    pub removed_member_ids: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadMemberListUpdate {
    pub guild_id: String,
    pub thread_id: String,
    pub members: Vec<ThreadMemberPresence>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TypingStart {
    pub channel_id: String,
    pub user_id: String,
    pub timestamp: i64,
    pub guild_id: Option<String>,
    pub member: Option<Member>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InviteDelete {
    pub code: String,
    pub guild_id: Option<String>,
    pub channel_id: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct WebhooksUpdate {
    pub guild_id: String,
    pub channel_id: String,
}
