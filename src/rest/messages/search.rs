use super::{Method, RequestOptions, RestClient, id};
use crate::{
    Error, Result,
    model::{Channel, Message, ThreadMember, limits},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, Default, Serialize)]
pub struct MessageSearch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_guild_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_channel_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub channel_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude_channel_id: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exact_phrases: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub author_id: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude_author_id: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub author_type: Vec<AuthorType>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mentions: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub has: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exclude_has: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub link_hostname: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachment_filename: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachment_extension: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_everyone: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_nsfw: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hits_per_page: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_by: Option<MessageSort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<SortOrder>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthorType {
    User,
    Bot,
    Webhook,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageSort {
    Timestamp,
    Relevance,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SortOrder {
    Asc,
    Desc,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MessageSearchResult {
    #[serde(default)]
    pub messages: Vec<Message>,
    pub channels: Option<Vec<Channel>>,
    pub threads: Option<Vec<Channel>>,
    #[serde(default)]
    pub total: u64,
    pub hits_per_page: Option<u8>,
    pub page: Option<u16>,
    #[serde(default)]
    pub indexing: bool,
    pub members: Option<Vec<ThreadMember>>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

impl RestClient {
    pub async fn search_messages(&self, search: &MessageSearch) -> Result<MessageSearchResult> {
        if search.context_guild_id.is_none() && search.context_channel_id.is_none() {
            return Err(Error::Configuration(
                "Micup message search needs a guild or channel ID",
            ));
        }
        for identifier in [
            &search.context_guild_id,
            &search.context_channel_id,
            &search.min_id,
            &search.max_id,
        ]
        .into_iter()
        .flatten()
        .chain(
            [
                &search.channel_ids,
                &search.exclude_channel_id,
                &search.author_id,
                &search.exclude_author_id,
                &search.mentions,
            ]
            .into_iter()
            .flatten(),
        ) {
            id(identifier)?;
        }
        if search
            .page
            .is_some_and(|page| !(1..=limits::SEARCH_PAGE).contains(&page))
            || search
                .hits_per_page
                .is_some_and(|hits| !(1..=limits::SEARCH_HITS_PER_PAGE).contains(&hits))
        {
            return Err(Error::Configuration("invalid Micup message search page"));
        }
        self.request_with(
            Method::POST,
            &["search", "messages"],
            Some(&json!(search)),
            RequestOptions {
                idempotent: true,
                ..RequestOptions::default()
            },
        )
        .await
    }
}
