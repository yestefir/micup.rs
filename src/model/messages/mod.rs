mod attachments;
mod metadata;
mod outgoing;

pub use attachments::{AttachmentReference, MessageAttachment, UploadedAttachment};
pub use metadata::{
    ChannelMention, MessageCall, MessageNonce, MessageSnapshot, MessageSnapshotContent,
    ReceivedMessageReference, message_reference_type, message_type,
};
pub use outgoing::{MessageBody, MessageReference};

use super::{Channel, Member, Sticker, User, embeds::Embed, vec_or_default};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub author: User,
    #[serde(default)]
    pub content: String,
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    #[serde(default)]
    pub flags: u64,
    pub timestamp: Option<String>,
    pub edited_timestamp: Option<String>,
    pub pinned: Option<bool>,
    pub tts: Option<bool>,
    pub webhook_id: Option<String>,
    pub mention_everyone: Option<bool>,
    pub member: Option<Member>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mentions: Vec<User>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mention_roles: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mention_channels: Vec<ChannelMention>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub users: Vec<User>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub embeds: Vec<Embed>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub attachments: Vec<MessageAttachment>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub reactions: Vec<MessageReaction>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub components: Vec<Value>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub stickers: Vec<Sticker>,
    pub nonce: Option<MessageNonce>,
    pub message_reference: Option<ReceivedMessageReference>,
    pub referenced_message: Option<Box<Message>>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub message_snapshots: Vec<MessageSnapshot>,
    pub call: Option<MessageCall>,
    pub thread: Option<Channel>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Emoji {
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub animated: bool,
    pub user: Option<User>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Emoji {
    pub fn for_reaction(&self) -> String {
        match self.id.as_deref().filter(|id| !id.is_empty()) {
            Some(id) => format!("{}:{id}", self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageReaction {
    pub count: u64,
    #[serde(default)]
    pub me: bool,
    pub emoji: Emoji,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
