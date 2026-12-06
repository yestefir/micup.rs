use super::{Method, RestClient, id};
use crate::rest::pagination::{page_limit, page_stream, snowflake_order};
use crate::{
    Error, Result,
    model::{User, limits::REACTION_USERS_PER_PAGE},
};
use futures_util::Stream;
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize)]
pub struct ReactionUsersPage {
    pub items: Vec<User>,
    pub has_more: bool,
    pub next_after: Option<String>,
}

impl RestClient {
    pub async fn add_reaction(&self, channel: &str, message: &str, emoji: &str) -> Result<()> {
        self.update_reaction(Method::PUT, channel, message, Some(emoji), Some("@me"))
            .await
    }

    pub async fn remove_reaction(&self, channel: &str, message: &str, emoji: &str) -> Result<()> {
        self.update_reaction(Method::DELETE, channel, message, Some(emoji), Some("@me"))
            .await
    }

    pub async fn delete_reactions(
        &self,
        channel: &str,
        message: &str,
        emoji: Option<&str>,
        user: Option<&str>,
    ) -> Result<()> {
        self.update_reaction(
            Method::DELETE,
            channel,
            message,
            emoji,
            user.map(id).transpose()?,
        )
        .await
    }

    async fn update_reaction(
        &self,
        method: Method,
        channel: &str,
        message: &str,
        emoji: Option<&str>,
        target: Option<&str>,
    ) -> Result<()> {
        let mut path = vec![
            "channels",
            id(channel)?,
            "messages",
            id(message)?,
            "reactions",
        ];
        if let Some(emoji) = emoji {
            path.push(emoji_segment(emoji)?);
        } else if target.is_some() {
            return Err(Error::Configuration(
                "deleting a user's Micup reaction requires an emoji",
            ));
        }
        path.extend(target);
        self.request::<Value>(method, &path, &[], None)
            .await
            .map(|_| ())
    }

    pub async fn list_reaction_users(
        &self,
        channel: &str,
        message: &str,
        emoji: &str,
        after: Option<&str>,
        limit: Option<u8>,
    ) -> Result<ReactionUsersPage> {
        let limit = page_limit(limit, REACTION_USERS_PER_PAGE)?;
        let query: Vec<_> = [
            ("after", after.map(id).transpose()?),
            ("limit", limit.as_deref()),
        ]
        .into_iter()
        .filter_map(|(name, value)| value.map(|value| (name, value)))
        .collect();
        self.request(
            Method::GET,
            &[
                "channels",
                id(channel)?,
                "messages",
                id(message)?,
                "reactions",
                emoji_segment(emoji)?,
                "users",
            ],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_reaction_users<'a>(
        &'a self,
        channel: &'a str,
        message: &'a str,
        emoji: &'a str,
    ) -> impl Stream<Item = Result<User>> + 'a {
        page_stream(None, move |after| async move {
            let page = self
                .list_reaction_users(
                    channel,
                    message,
                    emoji,
                    after.as_deref(),
                    Some(REACTION_USERS_PER_PAGE),
                )
                .await?;
            let next = match page.next_after {
                Some(next) if page.has_more => {
                    let endpoint = snowflake_order(&next)?;
                    let previous = after.as_deref().map(snowflake_order).transpose()?;
                    previous
                        .is_none_or(|previous| endpoint > previous)
                        .then_some(next)
                }
                _ => None,
            };
            Ok((page.items, next))
        })
    }
}

fn emoji_segment(emoji: &str) -> Result<&str> {
    if (1..=64).contains(&emoji.len()) {
        Ok(emoji)
    } else {
        Err(Error::Configuration("invalid Micup reaction emoji"))
    }
}
