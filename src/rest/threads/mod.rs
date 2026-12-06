mod forum;
mod members;

pub use forum::{ForumPost, ForumPostData, ForumPostInput};

use super::{
    Method, RestClient,
    channels::{valid_archive_duration, valid_slowmode},
    checked_limit,
    guilds::name_length,
    id, query_pairs,
};
use crate::{
    Error, Result,
    model::{Channel, Message, ThreadMember, channel_type, limits, vec_or_default},
};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum ThreadType {
    Announcement = channel_type::ANNOUNCEMENT_THREAD as u8,
    Public = channel_type::PUBLIC_THREAD as u8,
    Private = channel_type::PRIVATE_THREAD as u8,
}

impl Serialize for ThreadType {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_u8(*self as u8)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ThreadStart {
    pub name: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<ThreadType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_archive_duration: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_user: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invitable: Option<bool>,
}

impl ThreadStart {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: None,
            auto_archive_duration: None,
            rate_limit_per_user: None,
            invitable: None,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct ThreadEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_archive_duration: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_user: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invitable: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum ArchivedThreadKind {
    #[default]
    Public,
    Private,
    JoinedPrivate,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ThreadList {
    #[serde(default, deserialize_with = "vec_or_default")]
    pub threads: Vec<Channel>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub members: Vec<ThreadMember>,
    #[serde(default)]
    pub has_more: bool,
    pub total_results: Option<u64>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub first_messages: Vec<Message>,
}

#[derive(Clone, Debug, Default)]
pub struct ThreadSearch<'a> {
    pub name: Option<&'a str>,
    pub tags: &'a [&'a str],
    pub tag_setting: Option<&'a str>,
    pub archived: Option<bool>,
    pub sort_by: Option<&'a str>,
    pub sort_order: Option<&'a str>,
    pub limit: Option<u16>,
    pub offset: Option<u32>,
    pub min_id: Option<&'a str>,
    pub max_id: Option<&'a str>,
}

impl RestClient {
    pub async fn start_thread(
        &self,
        channel: &str,
        start: &ThreadStart,
        reason: Option<&str>,
    ) -> Result<Channel> {
        validate_start(
            &start.name,
            start.auto_archive_duration,
            start.rate_limit_per_user,
        )?;
        let mut body = serde_json::to_value(start)?;
        body["type"] = json!(start.kind.unwrap_or(ThreadType::Public));
        self.audited(
            Method::POST,
            &["channels", id(channel)?, "threads"],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn start_thread_from_message(
        &self,
        channel: &str,
        message: &str,
        start: &ThreadStart,
        reason: Option<&str>,
    ) -> Result<Channel> {
        validate_start(
            &start.name,
            start.auto_archive_duration,
            start.rate_limit_per_user,
        )?;
        if start.kind.is_some() || start.invitable.is_some() {
            return Err(Error::Configuration(
                "a Micup thread from a message takes name, archive duration and slowmode",
            ));
        }
        self.audited(
            Method::POST,
            &[
                "channels",
                id(channel)?,
                "messages",
                id(message)?,
                "threads",
            ],
            Some(&json!(start)),
            reason,
        )
        .await
    }

    pub async fn edit_thread(
        &self,
        thread: &str,
        edit: &ThreadEdit,
        reason: Option<&str>,
    ) -> Result<Channel> {
        if edit
            .name
            .as_deref()
            .is_some_and(|name| !name_length(name, limits::CHANNEL_NAME))
            || !valid_archive_duration(edit.auto_archive_duration)
            || !valid_slowmode(edit.rate_limit_per_user)
        {
            return Err(Error::Configuration("invalid Micup thread settings"));
        }
        if let Some(tags) = &edit.applied_tags {
            validate_applied_tags(tags)?;
        }
        self.audited(
            Method::PATCH,
            &["channels", id(thread)?],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn archive_thread(
        &self,
        thread: &str,
        archived: bool,
        reason: Option<&str>,
    ) -> Result<Channel> {
        self.edit_thread(
            thread,
            &ThreadEdit {
                archived: Some(archived),
                ..ThreadEdit::default()
            },
            reason,
        )
        .await
    }

    pub async fn lock_thread(
        &self,
        thread: &str,
        locked: bool,
        reason: Option<&str>,
    ) -> Result<Channel> {
        self.edit_thread(
            thread,
            &ThreadEdit {
                locked: Some(locked),
                ..ThreadEdit::default()
            },
            reason,
        )
        .await
    }

    pub async fn active_threads(&self, guild: &str) -> Result<ThreadList> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "threads", "active"],
            &[],
            None,
        )
        .await
    }

    pub async fn archived_threads(
        &self,
        channel: &str,
        kind: ArchivedThreadKind,
        before: Option<&str>,
        limit: Option<u16>,
    ) -> Result<ThreadList> {
        let channel = id(channel)?;
        if limit == Some(1) {
            return Err(Error::Configuration(
                "Micup archived thread limit starts at 2",
            ));
        }
        let limit = checked_limit(limit, 100)?;
        let query = query_pairs([("before", before), ("limit", limit.as_deref())]);
        let path: &[&str] = match kind {
            ArchivedThreadKind::Public => &["channels", channel, "threads", "archived", "public"],
            ArchivedThreadKind::Private => &["channels", channel, "threads", "archived", "private"],
            ArchivedThreadKind::JoinedPrivate => &[
                "channels", channel, "users", "@me", "threads", "archived", "private",
            ],
        };
        self.request(Method::GET, path, &query, None).await
    }

    pub async fn search_threads(
        &self,
        channel: &str,
        search: &ThreadSearch<'_>,
    ) -> Result<ThreadList> {
        if search
            .name
            .is_some_and(|name| name.chars().count() > limits::CHANNEL_NAME)
            || search.tags.len() > limits::FORUM_TAGS
        {
            return Err(Error::Configuration(
                "invalid Micup thread search name or tags",
            ));
        }
        let limit = checked_limit(search.limit, limits::THREAD_SEARCH_RESULTS)?;
        let offset = search.offset.map(|offset| offset.to_string());
        let archived = search
            .archived
            .map(|archived| if archived { "true" } else { "false" });
        let mut query = query_pairs([
            ("name", search.name),
            ("tag_setting", search.tag_setting),
            ("archived", archived),
            ("sort_by", search.sort_by),
            ("sort_order", search.sort_order),
            ("limit", limit.as_deref()),
            ("offset", offset.as_deref()),
            ("min_id", search.min_id.map(id).transpose()?),
            ("max_id", search.max_id.map(id).transpose()?),
        ]);
        for tag in search.tags {
            query.push(("tag", id(tag)?));
        }
        self.request(
            Method::GET,
            &["channels", id(channel)?, "threads", "search"],
            &query,
            None,
        )
        .await
    }
}

fn validate_start(name: &str, duration: Option<u16>, slowmode: Option<u16>) -> Result<()> {
    if !name_length(name, limits::CHANNEL_NAME)
        || !valid_archive_duration(duration)
        || !valid_slowmode(slowmode)
    {
        return Err(Error::Configuration(
            "invalid Micup thread name, archive duration or slowmode",
        ));
    }
    Ok(())
}

fn validate_applied_tags(tags: &[String]) -> Result<()> {
    if tags.len() > limits::APPLIED_TAGS {
        return Err(Error::Configuration("too many applied Micup forum tags"));
    }
    for tag in tags {
        id(tag)?;
    }
    Ok(())
}
