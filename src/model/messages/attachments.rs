use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct MessageAttachment {
    pub id: String,
    pub filename: String,
    pub url: Option<String>,
    pub proxy_url: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub size: Option<u64>,
    pub content_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub flags: Option<u64>,
    pub duration: Option<f64>,
    pub expires_at: Option<String>,
    pub content_hash: Option<String>,
    pub placeholder: Option<String>,
    pub nsfw: Option<bool>,
    pub waveform: Option<String>,
    pub expired: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Serialize)]
pub struct AttachmentReference {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UploadedAttachment {
    pub filename: String,
    pub upload_filename: String,
    pub file_size: usize,
    pub content_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
}
