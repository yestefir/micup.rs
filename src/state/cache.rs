use crate::model::{Member, Permissions, Role, channel_type, compute_permissions};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Cache {
    pub(super) guilds: HashMap<String, CachedGuild>,
    pub(super) channels: HashMap<String, Value>,
    pub(super) bot_id: Option<String>,
}

pub(super) struct CachedGuild {
    pub(super) info: Value,
    pub(super) roles: HashMap<String, Value>,
    pub(super) members: HashMap<String, Value>,
    pub(super) voices: HashMap<String, Value>,
}

impl Cache {
    pub(super) fn guild_mut(&mut self, id: &str) -> &mut CachedGuild {
        self.guilds.entry(id.into()).or_insert_with(|| CachedGuild {
            info: json!({"id":id}),
            roles: HashMap::new(),
            members: HashMap::new(),
            voices: HashMap::new(),
        })
    }

    pub(super) fn available_guild(&self, id: &str) -> Option<&CachedGuild> {
        self.guilds
            .get(id)
            .filter(|entry| entry.info["unavailable"].as_bool() != Some(true))
    }

    pub(super) fn store_channel(&mut self, data: &Value, guild_id: Option<&str>) {
        if let Some(id) = field(data, "id") {
            let current = self.channels.entry(id.into()).or_insert_with(|| json!({}));
            merge(current, data);
            if let Some(guild_id) = guild_id {
                current["guild_id"] = json!(guild_id);
            }
        }
    }

    pub(super) fn permissions(
        &self,
        guild_id: &str,
        user_id: &str,
        channel_id: Option<&str>,
    ) -> Option<Permissions> {
        let guild = self.available_guild(guild_id)?;
        let overwrites = if let Some(channel_id) = channel_id {
            let mut channel = self.channels.get(channel_id)?;
            if field(channel, "guild_id") != Some(guild_id) {
                return None;
            }
            if is_thread(channel) {
                channel = self.channels.get(field(channel, "parent_id")?)?;
                if field(channel, "guild_id") != Some(guild_id) {
                    return None;
                }
            }
            if channel["permission_overwrites"].is_null() {
                Vec::new()
            } else {
                decode(&channel["permission_overwrites"])?
            }
        } else {
            Vec::new()
        };
        let owner = field(&guild.info, "owner_id");
        if owner == Some(user_id) {
            return Some(Permissions::ALL);
        }
        let member: Member = decode(guild.members.get(user_id)?)?;
        let roles: HashMap<_, Role> = std::iter::once(guild_id)
            .chain(member.roles.iter().map(String::as_str))
            .filter_map(|id| {
                guild
                    .roles
                    .get(id)
                    .and_then(decode)
                    .map(|role| (id.to_owned(), role))
            })
            .collect();
        if !roles.contains_key(guild_id) {
            return None;
        }
        Some(compute_permissions(
            guild_id,
            owner,
            user_id,
            &roles,
            &member.roles,
            &overwrites,
        ))
    }
}

impl CachedGuild {
    pub(super) fn sorted_roles(&self) -> Vec<Role> {
        let mut roles: Vec<Role> = self.roles.values().filter_map(decode).collect();
        roles.sort_unstable_by(|a, b| {
            b.position
                .cmp(&a.position)
                .then_with(|| id_order(&a.id, &b.id))
        });
        roles
    }

    pub(super) fn highest_role(&self, guild_id: &str, user_id: &str) -> Option<Role> {
        let member: Member = decode(self.members.get(user_id)?)?;
        std::iter::once(guild_id)
            .chain(member.roles.iter().map(String::as_str))
            .filter_map(|id| self.roles.get(id).and_then(decode::<Role>))
            .max_by(|a, b| {
                a.position
                    .cmp(&b.position)
                    .then_with(|| id_order(&b.id, &a.id))
            })
    }
}

pub(super) fn merge(target: &mut Value, update: &Value) {
    if let Some(update) = update.as_object() {
        target
            .as_object_mut()
            .expect("cache record is an object")
            .extend(update.clone());
    }
}

pub(super) fn field<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str().filter(|value| !value.is_empty())
}

pub(super) fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn decode<T: DeserializeOwned>(value: &Value) -> Option<T> {
    T::deserialize(value).ok()
}

pub(super) fn is_thread(data: &Value) -> bool {
    let thread_types =
        u64::from(channel_type::ANNOUNCEMENT_THREAD)..=u64::from(channel_type::PRIVATE_THREAD);
    data["type"]
        .as_u64()
        .is_some_and(|kind| thread_types.contains(&kind))
}

pub(super) fn id_order(a: &str, b: &str) -> std::cmp::Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}
