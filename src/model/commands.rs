use super::{Patch, Permissions, vec_or_default};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize)]
pub struct CommandDefinition {
    #[serde(rename = "type")]
    pub kind: u8,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<CommandOption>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub name_localizations: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub description_localizations: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_member_permissions: Patch<Permissions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dm_permission: Option<bool>,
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
            default_member_permissions: Patch::Unset,
            dm_permission: None,
        }
    }

    pub fn user(name: impl Into<String>) -> Self {
        Self {
            kind: 2,
            description: None,
            ..Self::slash(name, "")
        }
    }

    pub fn message(name: impl Into<String>) -> Self {
        Self {
            kind: 3,
            description: None,
            ..Self::slash(name, "")
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CommandChoice {
    pub name: String,
    pub value: ChoiceValue,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub name_localizations: BTreeMap<String, String>,
    #[serde(default, skip_serializing)]
    pub name_localized: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ChoiceValue {
    Text(String),
    Number(serde_json::Number),
}

impl CommandChoice {
    pub fn text(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: ChoiceValue::Text(value.into()),
            name_localizations: BTreeMap::new(),
            name_localized: None,
        }
    }

    pub fn number(name: impl Into<String>, value: impl Into<serde_json::Number>) -> Self {
        Self {
            name: name.into(),
            value: ChoiceValue::Number(value.into()),
            name_localizations: BTreeMap::new(),
            name_localized: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum CommandOptionKind {
    Subcommand = 1,
    SubcommandGroup = 2,
    String = 3,
    Integer = 4,
    Boolean = 5,
    User = 6,
    Channel = 7,
    Role = 8,
    Mentionable = 9,
    Number = 10,
    Attachment = 11,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct CommandOption {
    #[serde(rename = "type")]
    pub kind: u8,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub name_localizations: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub description_localizations: BTreeMap<String, String>,
    #[serde(default, skip_serializing)]
    pub name_localized: Option<String>,
    #[serde(default, skip_serializing)]
    pub description_localized: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<CommandChoice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<CommandOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autocomplete: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_types: Vec<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_value: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_value: Option<serde_json::Number>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u16>,
}

impl CommandOption {
    pub fn of_kind(
        kind: CommandOptionKind,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self::new(kind as u8, name, description)
    }

    pub fn required(mut self, required: bool) -> Self {
        self.required = Some(required);
        self
    }

    pub fn autocomplete(mut self, autocomplete: bool) -> Self {
        self.autocomplete = Some(autocomplete);
        self
    }

    pub fn choice(mut self, choice: CommandChoice) -> Self {
        self.choices.push(choice);
        self
    }

    pub fn new(kind: u8, name: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            description: description.into(),
            name_localizations: BTreeMap::new(),
            description_localizations: BTreeMap::new(),
            name_localized: None,
            description_localized: None,
            required: None,
            choices: Vec::new(),
            options: Vec::new(),
            autocomplete: None,
            channel_types: Vec::new(),
            min_value: None,
            max_value: None,
            min_length: None,
            max_length: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CommandEdit {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<CommandOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_localizations: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_localizations: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub default_member_permissions: Patch<Permissions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dm_permission: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Command {
    pub id: String,
    pub application_id: String,
    pub guild_id: Option<String>,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: u8,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub options: Vec<CommandOption>,
    pub default_member_permissions: Option<Permissions>,
    pub dm_permission: Option<bool>,
    pub version: Option<String>,
    pub name_localizations: Option<BTreeMap<String, String>>,
    pub description_localizations: Option<BTreeMap<String, String>>,
    pub name_localized: Option<String>,
    pub description_localized: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}
