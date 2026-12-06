use super::{Session, ShardManager};
use crate::{Error, RestClient, Result};
use serde_json::Value;

impl Session {
    /// Resolves a channel using this shard's cache, then the REST API.
    /// A channel outside a guild returns `None`.
    pub async fn resolve_guild(&self, channel_id: &str) -> Result<Option<String>> {
        if let Some(guild) = self.state().guild_for_channel(channel_id) {
            return Ok(Some(guild));
        }
        let (channel, _) = lookup_channel(&self.rest, channel_id).await?;
        Ok(self.state().remember_channel_lookup(channel_id, channel))
    }
}

impl ShardManager {
    /// Resolves a channel across all shard caches, then the REST API.
    /// A REST result for a guild channel is cached on the shard that owns the guild.
    pub async fn resolve_guild(&self, channel_id: &str) -> Result<Option<String>> {
        if let Some(guild) = self
            .sessions()
            .iter()
            .find_map(|session| session.state().guild_for_channel(channel_id))
        {
            return Ok(Some(guild));
        }
        let (channel, guild) = lookup_channel(&self.rest, channel_id).await?;
        if let Some(shard) = guild
            .as_deref()
            .and_then(|guild| self.for_guild(guild).ok())
        {
            return Ok(shard.state().remember_channel_lookup(channel_id, channel));
        }
        Ok(guild)
    }
}

async fn lookup_channel(rest: &RestClient, channel_id: &str) -> Result<(Value, Option<String>)> {
    let channel: Value = rest.get_channel_as(channel_id).await?;
    if channel["id"].as_str() != Some(channel_id) {
        return Err(Error::Gateway("Micup returned a different channel"));
    }
    let guild = serde_json::from_value::<Option<String>>(channel["guild_id"].clone())?
        .filter(|id| !id.is_empty());
    Ok((channel, guild))
}
