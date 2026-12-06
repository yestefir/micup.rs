use super::cache::{Cache, CachedGuild, array, field, is_thread, merge};
use serde_json::{Value, json};

impl Cache {
    pub(super) fn apply(&mut self, name: &str, data: &Value) {
        if !data.is_object() {
            return;
        }
        let guild_id = field(data, "guild_id");
        match name {
            "READY" => {
                *self = Self::default();
                self.bot_id = field(&data["user"], "id").map(str::to_owned);
                for guild in array(data, "guilds") {
                    self.replace_guild(guild);
                }
                for channel in array(data, "private_channels") {
                    self.store_channel(channel, None);
                }
            }
            "GUILD_CREATE" | "GUILD_SYNC" => self.replace_guild(data),
            "GUILD_UPDATE" => {
                if let Some(id) = field(data, "id").or(guild_id) {
                    self.guild_mut(id).update_info(data);
                }
            }
            "GUILD_DELETE" => {
                if let Some(id) = field(data, "id").or(guild_id) {
                    if data["unavailable"].as_bool() == Some(true) {
                        self.guild_mut(id).info["unavailable"] = Value::Bool(true);
                    } else {
                        self.guilds.remove(id);
                        self.remove_guild_channels(id);
                    }
                }
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" | "THREAD_CREATE" | "THREAD_UPDATE" => {
                self.store_channel(data, guild_id)
            }
            "CHANNEL_UPDATE_BULK" => {
                for channel in array(data, "channels") {
                    self.store_channel(channel, guild_id);
                }
            }
            "CHANNEL_DELETE" | "THREAD_DELETE" => {
                if let Some(id) = field(data, "id") {
                    self.channels.remove(id);
                    if name == "CHANNEL_DELETE" {
                        self.channels.retain(|_, data| {
                            !is_thread(data) || field(data, "parent_id") != Some(id)
                        });
                    }
                }
            }
            "THREAD_LIST_SYNC" => {
                if let Some(id) = guild_id {
                    let parents = array(data, "channel_ids");
                    self.channels.retain(|_, channel| {
                        field(channel, "guild_id") != Some(id)
                            || !is_thread(channel)
                            || (!parents.is_empty() && !parents.contains(&channel["parent_id"]))
                    });
                    for thread in array(data, "threads") {
                        self.store_channel(thread, guild_id);
                    }
                }
            }
            _ => {
                if let Some(id) = guild_id {
                    self.apply_guild_event(id, name, data);
                }
            }
        }
    }

    fn apply_guild_event(&mut self, guild_id: &str, name: &str, data: &Value) {
        match name {
            "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" => {
                self.guild_mut(guild_id).store_role(&data["role"])
            }
            "GUILD_ROLE_UPDATE_BULK" => {
                let guild = self.guild_mut(guild_id);
                for role in array(data, "roles") {
                    guild.store_role(role);
                }
            }
            "GUILD_ROLE_DELETE" => {
                if let Some(role_id) = field(data, "role_id")
                    && let Some(guild) = self.guilds.get_mut(guild_id)
                {
                    guild.roles.remove(role_id);
                    for member in guild.members.values_mut() {
                        if let Some(roles) = member["roles"].as_array_mut() {
                            roles.retain(|role| role.as_str() != Some(role_id));
                        }
                    }
                }
            }
            "GUILD_MEMBER_ADD" | "GUILD_MEMBER_UPDATE" => {
                self.guild_mut(guild_id).store_member(data, None)
            }
            "GUILD_MEMBER_REMOVE" | "GUILD_BAN_ADD" => {
                if let Some(user_id) = field(&data["user"], "id")
                    && let Some(guild) = self.guilds.get_mut(guild_id)
                {
                    guild.members.remove(user_id);
                    guild.voices.remove(user_id);
                }
            }
            "GUILD_MEMBERS_CHUNK" => {
                let guild = self.guild_mut(guild_id);
                for member in array(data, "members") {
                    guild.store_member(member, None);
                }
            }
            "MESSAGE_CREATE" if data["member"].is_object() && data["author"].is_object() => {
                let mut member = data["member"].clone();
                member["user"] = data["author"].clone();
                self.guild_mut(guild_id).store_member(&member, None);
            }
            "VOICE_STATE_UPDATE" => self.guild_mut(guild_id).store_voice(data, guild_id),
            "GUILD_EMOJIS_UPDATE" | "GUILD_STICKERS_UPDATE" => {
                let key = if name == "GUILD_EMOJIS_UPDATE" {
                    "emojis"
                } else {
                    "stickers"
                };
                self.guild_mut(guild_id).info[key] = Value::Array(array(data, key).to_vec());
            }
            _ => {}
        }
    }

    fn replace_guild(&mut self, data: &Value) {
        let Some(id) = field(data, "id").or_else(|| field(data, "guild_id")) else {
            return;
        };
        let guild = self.guild_mut(id);
        if data["unavailable"].as_bool() == Some(true) {
            guild.info["unavailable"] = Value::Bool(true);
            return;
        }
        guild.info = json!({"id":id,"unavailable":false});
        guild.roles.clear();
        guild.members.clear();
        guild.update_info(data);
        guild.voices.clear();
        for member in array(data, "members") {
            guild.store_member(member, None);
        }
        for voice in array(data, "voice_states") {
            guild.store_voice(voice, id);
        }
        self.remove_guild_channels(id);
        for channel in array(data, "channels").iter().chain(array(data, "threads")) {
            self.store_channel(channel, Some(id));
        }
    }

    fn remove_guild_channels(&mut self, id: &str) {
        self.channels
            .retain(|_, data| field(data, "guild_id") != Some(id));
    }
}

impl CachedGuild {
    fn update_info(&mut self, data: &Value) {
        let target = self.info.as_object_mut().expect("guild info is an object");
        for info in [data["properties"].as_object(), data.as_object()]
            .into_iter()
            .flatten()
        {
            for (key, value) in info {
                if !matches!(
                    key.as_str(),
                    "id" | "guild_id"
                        | "properties"
                        | "channels"
                        | "threads"
                        | "voice_states"
                        | "members"
                        | "roles"
                ) {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
        for role in array(data, "roles") {
            self.store_role(role);
        }
    }

    fn store_role(&mut self, data: &Value) {
        if let Some(id) = field(data, "id") {
            merge(
                self.roles.entry(id.into()).or_insert_with(|| json!({})),
                data,
            );
        }
    }

    fn store_member(&mut self, data: &Value, user_id: Option<&str>) {
        if data.is_object()
            && let Some(id) = field(&data["user"], "id").or(user_id)
        {
            merge(
                self.members.entry(id.into()).or_insert_with(|| json!({})),
                data,
            );
        }
    }

    fn store_voice(&mut self, data: &Value, guild_id: &str) {
        if let Some(id) = field(data, "user_id") {
            if field(data, "channel_id").is_some() {
                let mut voice = data.clone();
                voice["guild_id"] = json!(guild_id);
                self.voices.insert(id.into(), voice);
            } else {
                self.voices.remove(id);
            }
            self.store_member(&data["member"], Some(id));
        }
    }
}
