mod cache;
mod events;

use crate::{
    Event,
    model::{Channel, Emoji, Guild, Member, Permissions, Role, Sticker, VoiceState},
};
use cache::{Cache, decode, field, id_order};
use serde_json::Value;
use std::sync::{Arc, RwLock};

/// A shard's Gateway cache. Lookups return owned snapshots.
#[derive(Clone, Default)]
pub struct GatewayState(Arc<RwLock<Cache>>);

impl GatewayState {
    pub fn clear(&self) {
        *self.0.write().expect("cache lock poisoned") = Cache::default();
    }

    pub fn apply(&self, event: &Event) {
        self.0
            .write()
            .expect("cache lock poisoned")
            .apply(&event.name, &event.data);
    }

    pub fn bot_id(&self) -> Option<String> {
        self.0.read().expect("cache lock poisoned").bot_id.clone()
    }

    pub fn guild_count(&self) -> usize {
        self.0.read().expect("cache lock poisoned").guilds.len()
    }

    /// Returns whether a known guild is temporarily unavailable.
    pub fn guild_unavailable(&self, guild_id: &str) -> bool {
        self.0
            .read()
            .expect("cache lock poisoned")
            .guilds
            .get(guild_id)
            .is_some_and(|guild| guild.info["unavailable"].as_bool() == Some(true))
    }

    pub fn guild_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self
            .0
            .read()
            .expect("cache lock poisoned")
            .guilds
            .keys()
            .cloned()
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn guild(&self, guild_id: &str) -> Option<Guild> {
        let cache = self.0.read().expect("cache lock poisoned");
        let entry = cache.available_guild(guild_id)?;
        let mut guild: Guild = decode(&entry.info)?;
        guild.roles = entry.sorted_roles();
        Some(guild)
    }

    /// Returns the cached guild owner ID, including while the guild is unavailable.
    pub fn owner_id(&self, guild_id: &str) -> Option<String> {
        let cache = self.0.read().expect("cache lock poisoned");
        cache
            .guilds
            .get(guild_id)
            .and_then(|guild| guild.info["owner_id"].as_str())
            .map(str::to_owned)
    }

    pub fn channel(&self, channel_id: &str) -> Option<Channel> {
        decode(
            self.0
                .read()
                .expect("cache lock poisoned")
                .channels
                .get(channel_id)?,
        )
    }

    pub fn remember_channel(&self, channel: &Value) {
        self.0
            .write()
            .expect("cache lock poisoned")
            .store_channel(channel, None);
    }

    pub(crate) fn remember_channel_lookup(
        &self,
        channel_id: &str,
        channel: Value,
    ) -> Option<String> {
        let mut cache = self.0.write().expect("cache lock poisoned");
        let current = cache
            .channels
            .entry(channel_id.into())
            .or_insert_with(|| serde_json::json!({}));
        // Gateway updates received during the REST request take precedence.
        if let (Value::Object(fields), Some(existing)) = (channel, current.as_object_mut()) {
            for (key, value) in fields {
                existing.entry(key).or_insert(value);
            }
        }
        field(current, "guild_id").map(str::to_owned)
    }

    pub fn guild_for_channel(&self, channel_id: &str) -> Option<String> {
        let cache = self.0.read().expect("cache lock poisoned");
        field(cache.channels.get(channel_id)?, "guild_id").map(str::to_owned)
    }

    pub fn channels(&self, guild_id: &str) -> Vec<Channel> {
        let cache = self.0.read().expect("cache lock poisoned");
        let mut channels: Vec<Channel> = cache
            .channels
            .values()
            .filter(|data| field(data, "guild_id") == Some(guild_id))
            .filter_map(decode)
            .collect();
        channels.sort_unstable_by(|a, b| {
            a.position
                .cmp(&b.position)
                .then_with(|| id_order(&a.id, &b.id))
        });
        channels
    }

    pub fn threads(&self, guild_id: &str) -> Vec<Channel> {
        self.channels(guild_id)
            .into_iter()
            .filter(Channel::is_thread)
            .collect()
    }

    /// Returns roles sorted by descending position and then snowflake ID.
    pub fn roles(&self, guild_id: &str) -> Vec<Role> {
        self.0
            .read()
            .expect("cache lock poisoned")
            .guilds
            .get(guild_id)
            .map_or_else(Vec::new, |guild| guild.sorted_roles())
    }

    /// Returns the guild's cached emoji snapshot.
    pub fn emojis(&self, guild_id: &str) -> Vec<Emoji> {
        let cache = self.0.read().expect("cache lock poisoned");
        cache
            .guilds
            .get(guild_id)
            .and_then(|guild| decode(&guild.info["emojis"]))
            .unwrap_or_default()
    }

    /// Returns the guild's cached sticker snapshot.
    pub fn stickers(&self, guild_id: &str) -> Vec<Sticker> {
        let cache = self.0.read().expect("cache lock poisoned");
        cache
            .guilds
            .get(guild_id)
            .and_then(|guild| decode(&guild.info["stickers"]))
            .unwrap_or_default()
    }

    /// Returns the number of cached members in a guild.
    pub fn member_count(&self, guild_id: &str) -> usize {
        self.0
            .read()
            .expect("cache lock poisoned")
            .guilds
            .get(guild_id)
            .map_or(0, |guild| guild.members.len())
    }

    /// Returns the number of cached channels, including private channels and threads.
    pub fn channel_count(&self) -> usize {
        self.0.read().expect("cache lock poisoned").channels.len()
    }

    pub fn role(&self, guild_id: &str, role_id: &str) -> Option<Role> {
        let cache = self.0.read().expect("cache lock poisoned");
        decode(cache.guilds.get(guild_id)?.roles.get(role_id)?)
    }

    pub fn member(&self, guild_id: &str, user_id: &str) -> Option<Member> {
        let cache = self.0.read().expect("cache lock poisoned");
        decode(cache.guilds.get(guild_id)?.members.get(user_id)?)
    }

    /// Returns cached role IDs for a member, preserving an empty role list.
    pub fn member_roles(&self, guild_id: &str, user_id: &str) -> Option<Vec<String>> {
        self.member(guild_id, user_id).map(|member| member.roles)
    }

    pub fn voice_state(&self, guild_id: &str, user_id: &str) -> Option<VoiceState> {
        let cache = self.0.read().expect("cache lock poisoned");
        decode(cache.guilds.get(guild_id)?.voices.get(user_id)?)
    }

    pub fn voice_channel(&self, guild_id: &str, user_id: &str) -> Option<String> {
        self.voice_state(guild_id, user_id)?.channel_id
    }

    /// Returns the bot's current voice channel in a guild.
    pub fn bot_voice_channel(&self, guild_id: &str) -> Option<String> {
        let bot_id = self.bot_id()?;
        self.voice_channel(guild_id, &bot_id)
    }

    pub fn voice_members(&self, guild_id: &str, channel_id: &str) -> Vec<String> {
        let cache = self.0.read().expect("cache lock poisoned");
        let mut ids: Vec<_> = cache
            .guilds
            .get(guild_id)
            .into_iter()
            .flat_map(|guild| &guild.voices)
            .filter(|(_, voice)| field(voice, "channel_id") == Some(channel_id))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort_unstable();
        ids
    }

    pub fn permissions(
        &self,
        guild_id: &str,
        user_id: &str,
        channel_id: Option<&str>,
    ) -> Option<Permissions> {
        self.0
            .read()
            .expect("cache lock poisoned")
            .permissions(guild_id, user_id, channel_id)
    }

    pub fn bot_permissions(&self, guild_id: &str, channel_id: Option<&str>) -> Option<Permissions> {
        let cache = self.0.read().expect("cache lock poisoned");
        cache.permissions(guild_id, cache.bot_id.as_deref()?, channel_id)
    }

    pub fn highest_role(&self, guild_id: &str, user_id: &str) -> Option<Role> {
        let cache = self.0.read().expect("cache lock poisoned");
        cache
            .available_guild(guild_id)?
            .highest_role(guild_id, user_id)
    }

    pub fn can_manage(&self, guild_id: &str, actor_id: &str, target_id: &str) -> bool {
        let cache = self.0.read().expect("cache lock poisoned");
        let Some(guild) = cache.available_guild(guild_id) else {
            return false;
        };
        let owner = field(&guild.info, "owner_id");
        if owner == Some(actor_id) {
            return true;
        }
        if owner == Some(target_id) {
            return false;
        }
        guild
            .highest_role(guild_id, actor_id)
            .zip(guild.highest_role(guild_id, target_id))
            .is_some_and(|(actor, target)| actor.position > target.position)
    }
}
