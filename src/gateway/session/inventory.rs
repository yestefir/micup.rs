use crate::{Error, Event, RestClient, Result, model::is_snowflake};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Mutex, MutexGuard},
    time::Duration,
};
use tokio::time::{Instant, interval, timeout};

const PAGE_SIZE: u16 = 1000;
const RETRY_DELAY: Duration = Duration::from_secs(10);
const SYNC_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildMemberInventory {
    pub guild_id: String,
    /// Member IDs mapped to their bot flag.
    pub members: HashMap<String, bool>,
    /// Whether REST pagination reached the last page.
    pub complete: bool,
    pub available: bool,
}

#[derive(Default)]
pub(super) struct MemberInventory(Mutex<BTreeMap<String, GuildEntry>>);

type Members = HashMap<String, bool>;

#[derive(Default)]
struct GuildEntry {
    members: Members,
    changes: Option<HashMap<String, Option<bool>>>,
    complete: bool,
    available: bool,
    retry_at: Option<Instant>,
}

impl MemberInventory {
    fn entries(&self) -> MutexGuard<'_, BTreeMap<String, GuildEntry>> {
        self.0.lock().expect("inventory lock poisoned")
    }

    pub(super) fn clear(&self) {
        self.entries().clear();
    }

    pub(super) fn snapshots(&self) -> Vec<GuildMemberInventory> {
        self.entries()
            .iter()
            .map(|(id, entry)| GuildMemberInventory {
                guild_id: id.clone(),
                members: entry.members.clone(),
                available: entry.available,
                complete: entry.complete,
            })
            .collect()
    }

    pub(super) fn observe(&self, event: &Event) {
        let data = &event.data;
        match event.name.as_str() {
            "READY" => {
                let mut entries = self.entries();
                entries.clear();
                for guild in array(&data["guilds"]) {
                    replace_guild(&mut entries, guild);
                }
            }
            "GUILD_CREATE" | "GUILD_SYNC" => replace_guild(&mut self.entries(), data),
            "GUILD_DELETE" => {
                if let Some(id) = guild_id(data) {
                    let mut entries = self.entries();
                    if data["unavailable"].as_bool() == Some(true) {
                        if let Some(entry) = entries.get_mut(id) {
                            entry.mark_unavailable();
                        }
                    } else {
                        entries.remove(id);
                    }
                }
            }
            "GUILD_MEMBER_ADD"
            | "GUILD_MEMBER_UPDATE"
            | "GUILD_MEMBER_REMOVE"
            | "VOICE_STATE_UPDATE" => {
                let user = if event.name == "VOICE_STATE_UPDATE" {
                    &data["member"]["user"]
                } else {
                    &data["user"]
                };
                if let Some((id, bot)) = member(user)
                    && let Some(guild) = data["guild_id"].as_str()
                    && let Some(entry) = self.entries().get_mut(guild)
                {
                    entry.observe(id, (event.name != "GUILD_MEMBER_REMOVE").then_some(bot));
                }
            }
            _ => {}
        }
    }

    pub(super) async fn run(&self, rest: &RestClient, ready: impl Fn() -> bool) {
        let mut wake = interval(Duration::from_secs(1));
        wake.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            wake.tick().await;
            while ready() {
                let Some(attempt) = self.start() else { break };
                let result = timeout(SYNC_TIMEOUT, attempt.fetch(rest)).await;
                attempt.finish(result.ok().and_then(Result::ok));
            }
        }
    }

    fn start(&self) -> Option<SyncAttempt<'_>> {
        let mut entries = self.entries();
        let (guild, entry) = entries.iter_mut().find(|(_, entry)| {
            entry.available
                && !entry.complete
                && entry.retry_at.is_none_or(|retry| Instant::now() >= retry)
        })?;
        entry.changes = Some(HashMap::new());
        Some(SyncAttempt {
            inventory: self,
            guild: guild.clone(),
        })
    }
}

impl GuildEntry {
    fn mark_unavailable(&mut self) {
        self.available = false;
        self.changes = None;
    }

    fn observe(&mut self, id: &str, bot: Option<bool>) {
        apply_member(&mut self.members, id.to_owned(), bot);
        if let Some(changes) = &mut self.changes {
            changes.insert(id.to_owned(), bot);
        }
    }
}

// A session has one worker. Replacing a guild or marking it unavailable discards
// its active delta, so an older HTTP response cannot overwrite the new entry.
struct SyncAttempt<'a> {
    inventory: &'a MemberInventory,
    guild: String,
}

impl SyncAttempt<'_> {
    async fn fetch(&self, rest: &RestClient) -> Result<Members> {
        let mut members = HashMap::new();
        let mut after: Option<String> = None;
        loop {
            let page = rest
                .list_members(&self.guild, after.as_deref(), Some(PAGE_SIZE))
                .await?;
            let mut last = None;
            for member in &page {
                let user = member
                    .user
                    .as_ref()
                    .filter(|user| is_snowflake(&user.id))
                    .ok_or(Error::Gateway("invalid Micup member inventory response"))?;
                last = Some(user.id.as_str());
                members.insert(user.id.clone(), user.bot);
            }
            if page.len() < usize::from(PAGE_SIZE) {
                return Ok(members);
            }
            after = Some(advance_cursor(last, after.as_deref())?.to_owned());
            if self
                .inventory
                .entries()
                .get(&self.guild)
                .is_none_or(|entry| entry.changes.is_none())
            {
                return Err(Error::Gateway(
                    "Micup guild changed during member inventory sync",
                ));
            }
        }
    }

    fn finish(&self, members: Option<Members>) {
        let mut entries = self.inventory.entries();
        let Some(entry) = entries.get_mut(&self.guild) else {
            return;
        };
        let Some(changes) = entry.changes.take() else {
            return;
        };
        if let Some(mut members) = members {
            for (id, bot) in changes {
                apply_member(&mut members, id, bot);
            }
            entry.members = members;
            entry.complete = true;
        } else {
            entry.retry_at = Some(Instant::now() + RETRY_DELAY);
        }
    }
}

impl Drop for SyncAttempt<'_> {
    fn drop(&mut self) {
        if let Some(entry) = self.inventory.entries().get_mut(&self.guild) {
            entry.changes = None;
        }
    }
}

fn replace_guild(entries: &mut BTreeMap<String, GuildEntry>, guild: &Value) {
    let Some(id) = guild_id(guild) else { return };
    if guild["unavailable"].as_bool() == Some(true) {
        entries.entry(id.to_owned()).or_default().mark_unavailable();
        return;
    }
    let members = array(&guild["members"]).iter().map(|m| &m["user"]);
    let voice_members = array(&guild["voice_states"])
        .iter()
        .map(|v| &v["member"]["user"]);
    entries.insert(
        id.to_owned(),
        GuildEntry {
            available: true,
            members: members
                .chain(voice_members)
                .filter_map(member)
                .map(|(id, bot)| (id.to_owned(), bot))
                .collect(),
            ..GuildEntry::default()
        },
    );
}

fn apply_member(members: &mut Members, id: String, bot: Option<bool>) {
    if let Some(bot) = bot {
        members.insert(id, bot);
    } else {
        members.remove(&id);
    }
}

fn guild_id(value: &Value) -> Option<&str> {
    value["id"]
        .as_str()
        .or_else(|| value["guild_id"].as_str())
        .filter(|id| is_snowflake(id))
}

fn member(user: &Value) -> Option<(&str, bool)> {
    let id = user["id"].as_str().filter(|id| is_snowflake(id))?;
    Some((id, user["bot"].as_bool().unwrap_or_default()))
}

fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn advance_cursor<'a>(last: Option<&'a str>, previous: Option<&str>) -> Result<&'a str> {
    let number = |value: &str| value.parse::<u64>().ok();
    last.filter(|last| {
        number(last).is_some_and(|end| previous.and_then(number).is_none_or(|start| end > start))
    })
    .ok_or(Error::Gateway(
        "Micup member inventory cursor did not advance",
    ))
}
