use super::{Channel, Member, Message, MessageAttachment, Permissions, Role, User, vec_or_default};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Interaction {
    pub id: String,
    pub application_id: String,
    pub token: String,
    #[serde(rename = "type")]
    pub kind: u8,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub locale: Option<String>,
    pub guild_locale: Option<String>,
    pub version: Option<u8>,
    pub user: Option<User>,
    pub member: Option<Member>,
    pub channel: Option<Channel>,
    pub message: Option<Message>,
    pub guild: Option<InteractionGuild>,
    pub app_permissions: Option<Permissions>,
    pub context: Option<u8>,
    pub attachment_size_limit: Option<u64>,
    pub authorizing_integration_owners: Option<BTreeMap<String, String>>,
    pub data: Option<InteractionData>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InteractionGuild {
    pub id: String,
    pub locale: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub features: Vec<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InteractionData {
    pub id: Option<String>,
    pub name: Option<String>,
    pub guild_id: Option<String>,
    pub custom_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<u8>,
    pub component_type: Option<u8>,
    pub target_id: Option<String>,
    #[serde(default)]
    pub options: Vec<InteractionOption>,
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub components: Vec<Value>,
    pub resolved: Option<Resolved>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InteractionOption {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Option<u8>,
    #[serde(default)]
    pub focused: bool,
    pub value: Option<Value>,
    #[serde(default)]
    pub options: Vec<InteractionOption>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Resolved {
    #[serde(default)]
    pub users: BTreeMap<String, User>,
    #[serde(default)]
    pub members: BTreeMap<String, Member>,
    #[serde(default)]
    pub roles: BTreeMap<String, Role>,
    #[serde(default)]
    pub channels: BTreeMap<String, Channel>,
    #[serde(default)]
    pub messages: BTreeMap<String, Message>,
    #[serde(default)]
    pub attachments: BTreeMap<String, MessageAttachment>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Modal {
    pub custom_id: String,
    pub title: String,
    pub components: Vec<Value>,
}
