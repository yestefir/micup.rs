mod messages;

pub use messages::{WebhookExecuteOptions, WebhookMessageEdit};

use super::{Method, RequestOptions, RestClient, guilds::name_length, id};
use crate::{
    Error, Result,
    model::{Patch, User, limits},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;

#[derive(Clone, Deserialize)]
pub struct Webhook {
    pub id: String,
    pub channel_id: String,
    pub guild_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: u8,
    pub name: Option<String>,
    pub avatar: Option<String>,
    pub user: Option<User>,
    pub token: Option<String>,
}

impl fmt::Debug for Webhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Webhook")
            .field("id", &self.id)
            .field("channel_id", &self.channel_id)
            .field("guild_id", &self.guild_id)
            .field("kind", &self.kind)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct WebhookEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub avatar: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<String>,
}

impl RestClient {
    pub async fn list_channel_webhooks(&self, channel: &str) -> Result<Vec<Webhook>> {
        self.request(
            Method::GET,
            &["channels", id(channel)?, "webhooks"],
            &[],
            None,
        )
        .await
    }

    pub async fn list_guild_webhooks(&self, guild: &str) -> Result<Vec<Webhook>> {
        self.request(Method::GET, &["guilds", id(guild)?, "webhooks"], &[], None)
            .await
    }

    pub async fn create_webhook(
        &self,
        channel: &str,
        name: &str,
        avatar: Option<&str>,
        reason: Option<&str>,
    ) -> Result<Webhook> {
        let edit = WebhookEdit {
            name: Some(name.to_owned()),
            avatar: avatar.map_or(Patch::Unset, |avatar| Patch::Set(avatar.to_owned())),
            channel_id: None,
        };
        edit.validate()?;
        self.audited(
            Method::POST,
            &["channels", id(channel)?, "webhooks"],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn get_webhook(&self, webhook: &str, token: Option<&str>) -> Result<Webhook> {
        self.request_with(
            Method::GET,
            &webhook_path(webhook, token)?,
            None,
            RequestOptions {
                anonymous: token.is_some(),
                ..RequestOptions::default()
            },
        )
        .await
    }

    pub async fn edit_webhook(
        &self,
        webhook: &str,
        token: Option<&str>,
        edit: &WebhookEdit,
        reason: Option<&str>,
    ) -> Result<Webhook> {
        edit.validate()?;
        if token.is_some() && edit.channel_id.is_some() {
            return Err(Error::Configuration(
                "moving a Micup webhook requires bot authentication",
            ));
        }
        self.request_with(
            Method::PATCH,
            &webhook_path(webhook, token)?,
            Some(&json!(edit)),
            RequestOptions {
                anonymous: token.is_some(),
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
    }

    pub async fn delete_webhook(
        &self,
        webhook: &str,
        token: Option<&str>,
        reason: Option<&str>,
    ) -> Result<()> {
        self.request_with::<Value>(
            Method::DELETE,
            &webhook_path(webhook, token)?,
            None,
            RequestOptions {
                anonymous: token.is_some(),
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
        .map(|_| ())
    }
}

impl WebhookEdit {
    fn validate(&self) -> Result<()> {
        if self
            .name
            .as_deref()
            .is_some_and(|name| !name_length(name, limits::WEBHOOK_NAME))
            || matches!(&self.avatar, Patch::Set(avatar) if avatar.is_empty())
            || (self.name.is_none() && self.avatar.is_unset() && self.channel_id.is_none())
        {
            return Err(Error::Configuration("invalid Micup webhook settings"));
        }
        if let Some(channel) = &self.channel_id {
            id(channel)?;
        }
        Ok(())
    }
}

fn webhook_path<'a>(webhook: &'a str, token: Option<&'a str>) -> Result<Vec<&'a str>> {
    let mut path = vec!["webhooks", id(webhook)?];
    if let Some(token) = token {
        if matches!(token, "" | "." | "..") {
            return Err(Error::Configuration("invalid Micup webhook token"));
        }
        path.push(token);
    }
    Ok(path)
}
