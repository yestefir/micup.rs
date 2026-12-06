use super::User;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Sticker {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub guild_id: Option<String>,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
    pub format_type: Option<u8>,
    pub animated: Option<bool>,
    pub available: Option<bool>,
    pub user: Option<User>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
