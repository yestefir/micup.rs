use super::{EmbedAuthor, EmbedField, EmbedFooter};
use crate::model::vec_or_default;
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Embed {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: Option<String>,
    pub color: Option<u32>,
    pub timestamp: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub fields: Vec<EmbedField>,
    pub image: Option<EmbedMedia>,
    pub thumbnail: Option<EmbedMedia>,
    pub audio: Option<EmbedMedia>,
    pub video: Option<EmbedMedia>,
    pub footer: Option<EmbedFooterInfo>,
    pub author: Option<EmbedAuthorInfo>,
    pub provider: Option<EmbedProvider>,
    pub nsfw: Option<bool>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub children: Vec<Embed>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmbedMedia {
    pub url: String,
    pub proxy_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<f64>,
    pub description: Option<String>,
    pub content_type: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmbedProvider {
    pub name: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmbedAuthorInfo {
    #[serde(flatten)]
    pub author: EmbedAuthor,
    pub proxy_icon_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EmbedFooterInfo {
    #[serde(flatten)]
    pub footer: EmbedFooter,
    pub proxy_icon_url: Option<String>,
}
