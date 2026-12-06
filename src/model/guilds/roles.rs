use crate::model::Permissions;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct PermissionOverwrite {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: u8,
    #[serde(default)]
    pub allow: Permissions,
    #[serde(default)]
    pub deny: Permissions,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: Option<String>,
    pub color: Option<u32>,
    pub colors: Option<RoleColors>,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub permissions: Permissions,
    pub hoist: Option<bool>,
    pub hoist_position: Option<i64>,
    pub mentionable: Option<bool>,
    pub managed: Option<bool>,
    pub icon: Option<String>,
    pub unicode_emoji: Option<String>,
    pub icon_emoji_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct RoleColors {
    #[serde(default)]
    pub primary_color: u32,
    pub secondary_color: Option<u32>,
    pub tertiary_color: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
