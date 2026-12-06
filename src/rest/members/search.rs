use crate::{
    Error, Result,
    model::Member,
    rest::{Method, RequestOptions, RestClient, SortOrder, id},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemberSearch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub role_ids: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub join_source_type: Vec<u8>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub source_invite_code: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_bot: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joined_at_gte: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joined_at_lte: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_created_at_gte: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_created_at_lte: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_by: Option<MemberSort>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_order: Option<SortOrder>,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MemberSort {
    JoinedAt,
    Relevance,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberSearchPage {
    pub guild_id: String,
    #[serde(default)]
    pub members: Vec<MemberSearchHit>,
    #[serde(default)]
    pub page_result_count: u64,
    #[serde(default)]
    pub total_result_count: u64,
    #[serde(default)]
    pub indexing: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MemberSearchHit {
    pub id: String,
    pub guild_id: String,
    pub user_id: String,
    pub username: String,
    pub discriminator: Option<String>,
    pub global_name: Option<String>,
    pub nickname: Option<String>,
    #[serde(default)]
    pub role_ids: Vec<String>,
    pub joined_at: Option<u64>,
    pub is_bot: bool,
    pub supplemental: Option<MemberSearchSupplemental>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct MemberSearchSupplemental {
    pub join_source_type: Option<u8>,
    pub source_invite_code: Option<String>,
    pub inviter_id: Option<String>,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, Value>,
}

impl RestClient {
    pub async fn find_members(&self, guild: &str, query: &str, limit: u16) -> Result<Vec<Member>> {
        if query.chars().count() > 100 || !(1..=1000).contains(&limit) {
            return Err(Error::Configuration("invalid Micup member name search"));
        }
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "members", "search"],
            &[("query", query), ("limit", &limit.to_string())],
            None,
        )
        .await
    }

    pub async fn search_members(
        &self,
        guild: &str,
        search: &MemberSearch,
    ) -> Result<MemberSearchPage> {
        let reversed = |low: Option<u64>, high: Option<u64>| {
            low.zip(high).is_some_and(|(low, high)| low > high)
        };
        if search
            .query
            .as_ref()
            .is_some_and(|query| query.chars().count() > 100)
            || search
                .limit
                .is_some_and(|limit| !(1..=100).contains(&limit))
            || [
                search.role_ids.len(),
                search.source_invite_code.len(),
                search.join_source_type.len(),
            ]
            .into_iter()
            .any(|count| count > 10)
            || search.join_source_type.iter().any(|value| {
                !matches!(
                    *value,
                    crate::model::constants::join_source::CREATOR
                        | crate::model::constants::join_source::INSTANT_INVITE
                        | crate::model::constants::join_source::VANITY_URL
                        | crate::model::constants::join_source::BOT_INVITE
                        | crate::model::constants::join_source::ADMIN_FORCE_ADD
                        | crate::model::constants::join_source::DISCOVERY
                )
            })
            || search.source_invite_code.iter().any(String::is_empty)
            || reversed(search.joined_at_gte, search.joined_at_lte)
            || reversed(search.user_created_at_gte, search.user_created_at_lte)
        {
            return Err(Error::Configuration("invalid Micup member search"));
        }
        for role in &search.role_ids {
            id(role)?;
        }
        self.request_with(
            Method::POST,
            &["guilds", id(guild)?, "members-search"],
            Some(&json!(search)),
            RequestOptions {
                idempotent: true,
                ..RequestOptions::default()
            },
        )
        .await
    }
}
