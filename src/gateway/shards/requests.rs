use super::ShardManager;
use crate::{
    Error, Result,
    gateway::{
        ChannelMemberCount, GuildCount, GuildMembersRequest, Subscription,
        requests::{MAX_GUILD_COUNTS, validate_subscriptions},
    },
    model::Member,
};
use futures_util::future::try_join_all;
use std::collections::{BTreeMap, HashSet};

impl ShardManager {
    pub async fn request_members(
        &self,
        guild: &str,
        request: &GuildMembersRequest,
    ) -> Result<Vec<Member>> {
        self.for_guild(guild)?
            .sender()?
            .request_members(guild, request)
            .await
    }

    pub async fn request_channel_member_counts(
        &self,
        guild: &str,
        channels: &[&str],
    ) -> Result<Vec<ChannelMemberCount>> {
        self.for_guild(guild)?
            .sender()?
            .request_channel_member_counts(guild, channels)
            .await
    }

    /// Batches distinct guild IDs by their owning shard and requests counts in parallel.
    pub async fn request_guild_counts(&self, guild_ids: &[&str]) -> Result<Vec<GuildCount>> {
        if guild_ids.is_empty() {
            return Err(Error::Configuration(
                "at least one Micup guild ID is required",
            ));
        }
        let mut groups = BTreeMap::new();
        let mut seen = HashSet::new();
        for guild in guild_ids
            .iter()
            .copied()
            .filter(|guild| seen.insert(*guild))
        {
            let shard = self.for_guild(guild)?;
            let (_, group) = groups
                .entry(shard.shard().id)
                .or_insert_with(|| (shard, Vec::new()));
            group.push(guild);
        }
        let mut work = Vec::new();
        for (shard, ids) in groups.into_values() {
            let sender = shard.sender()?;
            for batch in ids.chunks(MAX_GUILD_COUNTS) {
                let sender = sender.clone();
                let batch = batch.to_vec();
                work.push(async move { sender.request_guild_counts(&batch).await });
            }
        }
        Ok(try_join_all(work).await?.into_iter().flatten().collect())
    }

    /// Sends each guild subscription on its owning shard.
    pub async fn subscribe(&self, subscriptions: &BTreeMap<String, Subscription>) -> Result<()> {
        validate_subscriptions(subscriptions)?;
        let mut groups = BTreeMap::new();
        for (guild, subscription) in subscriptions {
            let shard = self.for_guild(guild)?;
            let (_, group) = groups
                .entry(shard.shard().id)
                .or_insert_with(|| (shard, BTreeMap::new()));
            group.insert(guild.clone(), subscription.clone());
        }
        let mut work = Vec::with_capacity(groups.len());
        for (shard, group) in groups.into_values() {
            let sender = shard.sender()?;
            work.push(async move { sender.send_subscriptions(&group).await });
        }
        try_join_all(work).await.map(|_| ())
    }
}
