mod registry;

use super::{
    GatewaySender, OP_LAZY_REQUEST, OP_REQUEST_CHANNEL_MEMBER_COUNTS, OP_REQUEST_GUILD_COUNTS,
    OP_REQUEST_GUILD_MEMBERS,
};
use crate::{Error, Result, model::Member};
pub(crate) use registry::MemberPacing;
pub(super) use registry::Requests;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    time::Duration,
};
use tokio::time::timeout;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const MEMBER_CHUNK_LIMIT: usize = 16_384;
pub(super) const MAX_GUILD_COUNTS: usize = 100;

#[derive(Clone, Debug, Deserialize)]
pub struct GuildCount {
    pub guild_id: String,
    pub member_count: u64,
    pub online_count: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ChannelMemberCount {
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub member_count: u64,
    pub online_count: u64,
}

#[derive(Clone, Debug, Default)]
pub struct GuildMembersRequest {
    pub query: String,
    pub limit: u8,
    pub user_ids: Vec<String>,
    pub presences: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Subscription {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub typing: Option<bool>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub member_list_channels: BTreeMap<String, Vec<[u32; 2]>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub members: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threads: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_member_lists: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Counts<T> {
    counts: Vec<T>,
}

#[derive(Deserialize)]
struct MemberChunk {
    guild_id: String,
    chunk_index: usize,
    chunk_count: usize,
    members: Vec<Member>,
}

impl GatewaySender {
    pub async fn request_guild_counts(&self, ids: &[&str]) -> Result<Vec<GuildCount>> {
        let ids = unique_ids(ids.iter().copied(), MAX_GUILD_COUNTS)?;
        self.request_counts(
            OP_REQUEST_GUILD_COUNTS,
            "GUILD_COUNTS_UPDATE",
            json!({"guild_ids": ids}),
        )
        .await
    }

    pub async fn request_channel_member_counts(
        &self,
        guild_id: &str,
        ids: &[&str],
    ) -> Result<Vec<ChannelMemberCount>> {
        require_id(guild_id)?;
        let ids = unique_ids(ids.iter().copied(), 25)?;
        self.request_counts(
            OP_REQUEST_CHANNEL_MEMBER_COUNTS,
            "CHANNEL_MEMBER_COUNTS_UPDATE",
            json!({
                "guild_id": guild_id, "channel_ids": ids
            }),
        )
        .await
    }

    async fn request_counts<T: DeserializeOwned>(
        &self,
        opcode: u8,
        event: &'static str,
        data: Value,
    ) -> Result<Vec<T>> {
        timeout(REQUEST_TIMEOUT, async {
            let _permit = self
                .requests
                .count_slots
                .acquire()
                .await
                .map_err(|_| Error::GatewayDisconnected)?;
            let mut request = self.requests.register(opcode, event)?;
            self.send(opcode, request.payload(data)).await?;
            let counts: Counts<T> = request.receive().await?;
            Ok(counts.counts)
        })
        .await
        .map_err(|_| Error::GatewayRequestTimedOut(opcode))?
    }

    pub async fn request_members(
        &self,
        guild_id: &str,
        options: &GuildMembersRequest,
    ) -> Result<Vec<Member>> {
        require_id(guild_id)?;
        if options.limit > 100 || (!options.query.is_empty() && !options.user_ids.is_empty()) {
            return Err(Error::Configuration("invalid Micup member request"));
        }
        let mut data = json!({
            "guild_id": guild_id, "query": options.query, "limit": options.limit,
            "presences": options.presences,
        });
        if !options.user_ids.is_empty() {
            data["user_ids"] = json!(unique_ids(
                options.user_ids.iter().map(String::as_str),
                100
            )?);
        }
        let full = options.query.is_empty() && options.limit == 0 && options.user_ids.is_empty();
        timeout(REQUEST_TIMEOUT, async {
            let _permit = self
                .requests
                .member_slots
                .acquire()
                .await
                .map_err(|_| Error::GatewayDisconnected)?;
            tokio::select! {
                biased;
                _ = self.commands.closed() => return Err(Error::GatewayDisconnected),
                result = self.requests.pace_members(guild_id, full) => result?,
            }
            let mut request = self
                .requests
                .register(OP_REQUEST_GUILD_MEMBERS, "GUILD_MEMBERS_CHUNK")?;
            self.send(OP_REQUEST_GUILD_MEMBERS, request.payload(data))
                .await?;
            let mut chunks = BTreeMap::new();
            let mut count = None;
            loop {
                let chunk: MemberChunk = request.receive().await?;
                if chunk.guild_id != guild_id {
                    continue;
                }
                if !(1..=MEMBER_CHUNK_LIMIT).contains(&chunk.chunk_count)
                    || chunk.chunk_index >= chunk.chunk_count
                    || *count.get_or_insert(chunk.chunk_count) != chunk.chunk_count
                {
                    return Err(Error::Gateway("invalid Micup member chunks"));
                }
                chunks.insert(chunk.chunk_index, chunk.members);
                if chunks.len() == chunk.chunk_count {
                    return Ok(chunks.into_values().flatten().collect());
                }
            }
        })
        .await
        .map_err(|_| Error::GatewayRequestTimedOut(OP_REQUEST_GUILD_MEMBERS))?
    }

    pub async fn subscribe(&self, subscriptions: &BTreeMap<String, Subscription>) -> Result<()> {
        validate_subscriptions(subscriptions)?;
        self.send_subscriptions(subscriptions).await
    }

    pub(in crate::gateway) async fn send_subscriptions(
        &self,
        subscriptions: &BTreeMap<String, Subscription>,
    ) -> Result<()> {
        self.send(OP_LAZY_REQUEST, json!({"subscriptions": subscriptions}))
            .await
    }
}

pub(super) fn validate_subscriptions(subscriptions: &BTreeMap<String, Subscription>) -> Result<()> {
    if subscriptions.is_empty() {
        return Err(Error::Configuration(
            "at least one Micup guild subscription is required",
        ));
    }
    for (guild, subscription) in subscriptions {
        require_id(guild)?;
        validate_optional_ids(subscription.members.as_deref(), 1000)?;
        validate_optional_ids(subscription.thread_member_lists.as_deref(), 10)?;
        for (channel, ranges) in &subscription.member_list_channels {
            require_id(channel)?;
            if ranges.len() > 10
                || ranges
                    .iter()
                    .any(|&[start, end]| end < start || end > 100_000 || end - start >= 100)
            {
                return Err(Error::Configuration("invalid Micup member list range"));
            }
        }
    }
    Ok(())
}

fn unique_ids<'a>(values: impl Iterator<Item = &'a str>, limit: usize) -> Result<Vec<&'a str>> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for id in values {
        require_id(id)?;
        if seen.insert(id) {
            unique.push(id);
            if unique.len() > limit {
                return Err(Error::Configuration("too many Micup IDs"));
            }
        }
    }
    if unique.is_empty() {
        return Err(Error::Configuration("at least one Micup ID is required"));
    }
    Ok(unique)
}

fn validate_optional_ids(values: Option<&[String]>, limit: usize) -> Result<()> {
    if let Some(values) = values {
        if values.len() > limit {
            return Err(Error::Configuration("too many Micup subscription IDs"));
        }
        for id in values {
            require_id(id)?;
        }
    }
    Ok(())
}

fn require_id(value: &str) -> Result<()> {
    if crate::model::is_snowflake(value) {
        Ok(())
    } else {
        Err(Error::Configuration("invalid Micup ID"))
    }
}
