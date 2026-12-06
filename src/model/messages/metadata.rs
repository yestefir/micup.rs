use super::MessageAttachment;
use crate::model::{Sticker, embeds::Embed, vec_or_default};
use serde::{Deserialize, Deserializer, Serialize, de};
use serde_json::{Map, Number, Value};
use std::collections::BTreeMap;

/// Message kind codes returned by Micup.
pub mod message_type {
    pub const DEFAULT: u16 = 0;
    pub const RECIPIENT_ADD: u16 = 1;
    pub const RECIPIENT_REMOVE: u16 = 2;
    pub const CALL: u16 = 3;
    pub const CHANNEL_NAME_CHANGE: u16 = 4;
    pub const CHANNEL_ICON_CHANGE: u16 = 5;
    pub const CHANNEL_PINNED_MESSAGE: u16 = 6;
    pub const USER_JOIN: u16 = 7;
    pub const CHANNEL_FOLLOW_ADD: u16 = 12;
    pub const THREAD_CREATED: u16 = 18;
    pub const REPLY: u16 = 19;
    pub const THREAD_STARTER_MESSAGE: u16 = 21;
}

/// Message reference kinds sent by Micup.
pub mod message_reference_type {
    pub const DEFAULT: u16 = 0;
    pub const FORWARD: u16 = 1;
}

/// A reference decoded from a message. See `MessageReference` for sending replies.
#[derive(Clone, Debug, Deserialize)]
pub struct ReceivedMessageReference {
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    pub message_id: Option<String>,
    pub channel_id: Option<String>,
    pub guild_id: Option<String>,
    pub attachment_ids: Option<Vec<String>>,
    pub embed_indices: Option<Vec<u32>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum MessageNonce {
    Text(String),
    Number(Number),
}

impl From<String> for MessageNonce {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<&str> for MessageNonce {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<u64> for MessageNonce {
    fn from(value: u64) -> Self {
        Self::Number(value.into())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelMention {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageCall {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub participants: Vec<String>,
    pub ended_timestamp: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A forwarded message snapshot, with support for wrapped and flat payloads.
#[derive(Clone, Debug)]
pub struct MessageSnapshot {
    pub message: MessageSnapshotContent,
    pub extra: BTreeMap<String, Value>,
}

impl<'de> Deserialize<'de> for MessageSnapshot {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let mut envelope = Map::<String, Value>::deserialize(source)?;
        let content = envelope
            .remove("message")
            .unwrap_or_else(|| Value::Object(std::mem::take(&mut envelope)));
        let message = serde_json::from_value(content).map_err(de::Error::custom)?;
        Ok(Self {
            message,
            extra: envelope.into_iter().collect(),
        })
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageSnapshotContent {
    #[serde(default)]
    pub content: String,
    pub timestamp: Option<String>,
    pub edited_timestamp: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mentions: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mention_roles: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub mention_channels: Vec<ChannelMention>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub embeds: Vec<Embed>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub attachments: Vec<MessageAttachment>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub stickers: Vec<Sticker>,
    #[serde(rename = "type")]
    pub kind: Option<u16>,
    pub flags: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
