use super::{
    EventMux, GUILD_MEMBER_ADD, GUILD_MEMBER_UPDATE, GUILD_MEMBERS_CHUNK, HandlerId, USER_UPDATE,
};
use crate::{Event, Result};
use serde_json::Value;
use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildTagChange {
    pub user_id: String,
    pub guild_id: Option<String>,
    pub previous: Option<String>,
    pub current: Option<String>,
}

impl GuildTagChange {
    pub fn cleared(&self) -> bool {
        self.current.is_none()
    }
}

pub struct GuildTagListener([HandlerId; 4]);

#[derive(Default)]
struct TagTracker(Mutex<HashMap<String, String>>);

impl EventMux {
    /// Tracks tag changes from member and user dispatches. Member chunks seed the tracker.
    pub fn on_guild_tag_change<H, F>(&self, handler: H) -> GuildTagListener
    where
        H: Fn(GuildTagChange, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let tracker = Arc::new(TagTracker::default());
        let handler = Arc::new(handler);
        let add = |name: &str, member: bool| {
            let tracker = tracker.clone();
            let handler = handler.clone();
            self.on_raw(name, move |event| {
                let (user, guild) = if member {
                    (&event.data["user"], event.data["guild_id"].as_str())
                } else {
                    (&event.data, None)
                };
                let result = tracker
                    .observe(user, guild)
                    .map(|change| handler(change, event));
                async move {
                    match result {
                        Some(future) => future.await,
                        None => Ok(()),
                    }
                }
            })
        };
        let user = add(USER_UPDATE.name(), false);
        let joined = add(GUILD_MEMBER_ADD.name(), true);
        let updated = add(GUILD_MEMBER_UPDATE.name(), true);
        let chunk = self.on_raw(GUILD_MEMBERS_CHUNK.name(), move |event| {
            if let Some(members) = event.data["members"].as_array() {
                for member in members {
                    tracker.observe(&member["user"], None);
                }
            }
            async { Ok(()) }
        });
        GuildTagListener([user, joined, updated, chunk])
    }

    pub fn remove_guild_tag_listener(&self, listener: GuildTagListener) {
        for handler in listener.0 {
            self.remove(handler);
        }
    }
}

impl TagTracker {
    fn observe(&self, user: &Value, guild: Option<&str>) -> Option<GuildTagChange> {
        let id = user["id"].as_str().filter(|id| !id.is_empty())?;
        let tag = match user.get("tag_guild_id")? {
            Value::Null => None,
            Value::String(tag) if tag.is_empty() => None,
            Value::String(tag) => Some(tag.clone()),
            _ => return None,
        };
        let mut known = self.0.lock().expect("guild tag tracker lock poisoned");
        let previous = if let Some(tag) = &tag {
            known.insert(id.to_owned(), tag.clone())
        } else {
            known.remove(id)
        };
        if previous == tag {
            return None;
        }
        Some(GuildTagChange {
            user_id: id.to_owned(),
            guild_id: guild.map(str::to_owned),
            previous,
            current: tag,
        })
    }
}
