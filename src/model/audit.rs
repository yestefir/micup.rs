use super::{Channel, User, vec_or_default};
use serde::{Deserialize, Deserializer, de};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct AuditLog {
    #[serde(
        rename = "audit_log_entries",
        default,
        deserialize_with = "vec_or_default"
    )]
    pub entries: Vec<AuditLogEntry>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub users: Vec<User>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub webhooks: Vec<AuditLogWebhook>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub threads: Vec<Channel>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AuditLogEntry {
    pub id: String,
    pub action_type: u16,
    pub user_id: Option<String>,
    pub target_id: Option<String>,
    pub reason: Option<String>,
    pub options: Option<AuditLogOptions>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub changes: Vec<AuditLogChange>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AuditLogChange {
    pub key: String,
    #[serde(default)]
    pub old_value: Value,
    #[serde(default)]
    pub new_value: Value,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AuditLogOptions {
    pub channel_id: Option<String>,
    pub message_id: Option<String>,
    pub id: Option<String>,
    #[serde(rename = "type", default, deserialize_with = "optional_integer")]
    pub kind: Option<u64>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub count: Option<u64>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub delete_message_seconds: Option<u64>,
    pub inviter_id: Option<String>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub max_age: Option<u64>,
    #[serde(default, deserialize_with = "optional_integer")]
    pub max_uses: Option<u64>,
    pub role_name: Option<String>,
    pub temporary: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct AuditLogWebhook {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Option<u8>,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub name: Option<String>,
    #[serde(alias = "avatar")]
    pub avatar_hash: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

fn optional_integer<'de, D: Deserializer<'de>>(source: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Integer {
        Number(u64),
        Decimal(String),
    }

    match Option::<Integer>::deserialize(source)? {
        Some(Integer::Number(value)) => Ok(Some(value)),
        Some(Integer::Decimal(value)) => value.parse().map(Some).map_err(de::Error::custom),
        None => Ok(None),
    }
}
