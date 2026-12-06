use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    #[serde(default)]
    pub bot: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Application {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Message {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    pub author: User,
    #[serde(default)]
    pub content: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MessageBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub components: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed_mentions: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_reference: Option<MessageReference>,
}

impl MessageBody {
    pub fn text(content: impl Into<String>) -> Self {
        Self {
            content: Some(content.into()),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MessageReference {
    pub message_id: String,
    pub channel_id: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommandDefinition {
    #[serde(rename = "type")]
    pub kind: u8,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Value>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub name_localizations: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub description_localizations: BTreeMap<String, String>,
}

impl CommandDefinition {
    pub fn slash(name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            kind: 1,
            name: name.into(),
            description: Some(description.into()),
            options: Vec::new(),
            name_localizations: BTreeMap::new(),
            description_localizations: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Command {
    pub id: String,
    pub application_id: String,
    pub guild_id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: u8,
}

#[derive(Clone, Deserialize)]
pub struct Interaction {
    pub id: String,
    pub application_id: String,
    pub token: String,
    #[serde(rename = "type")]
    pub kind: u8,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub locale: Option<String>,
    pub data: Option<InteractionData>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InteractionData {
    pub name: Option<String>,
    pub custom_id: Option<String>,
    #[serde(default)]
    pub options: Vec<InteractionOption>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InteractionOption {
    pub name: String,
    pub value: Option<Value>,
    #[serde(default)]
    pub options: Vec<InteractionOption>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ready {
    pub session_id: String,
    pub user: User,
}
