use super::{Method, RestClient, id};
use crate::{
    Error, Result,
    model::{Channel, Guild, User, limits},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct InviteCreate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_age: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_uses: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temporary: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unique: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Invite {
    pub code: String,
    #[serde(rename = "type")]
    pub kind: Option<u8>,
    pub guild_id: Option<String>,
    pub channel_id: Option<String>,
    pub guild: Option<Guild>,
    pub channel: Option<Channel>,
    pub inviter: Option<User>,
    pub uses: Option<u32>,
    pub max_uses: Option<u32>,
    pub max_age: Option<u32>,
    pub temporary: Option<bool>,
    pub created_at: Option<String>,
    pub expires_at: Option<String>,
    pub member_count: Option<u64>,
    pub presence_count: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl RestClient {
    pub async fn get_invite(&self, code: &str) -> Result<Invite> {
        self.request(Method::GET, &["invites", code], &[], None)
            .await
    }

    pub async fn create_invite(
        &self,
        channel: &str,
        create: &InviteCreate,
        reason: Option<&str>,
    ) -> Result<Invite> {
        if create.max_age.is_some_and(|age| age > limits::INVITE_AGE)
            || create
                .max_uses
                .is_some_and(|uses| uses > limits::INVITE_USES)
        {
            return Err(Error::Configuration(
                "invalid Micup invite expiry or maximum uses",
            ));
        }
        self.audited(
            Method::POST,
            &["channels", id(channel)?, "invites"],
            Some(&serde_json::to_value(create)?),
            reason,
        )
        .await
    }

    pub async fn delete_invite(&self, code: &str, reason: Option<&str>) -> Result<()> {
        self.audited_empty(Method::DELETE, &["invites", code], None, reason)
            .await
    }

    pub async fn list_channel_invites(&self, channel: &str) -> Result<Vec<Invite>> {
        self.request(
            Method::GET,
            &["channels", id(channel)?, "invites"],
            &[],
            None,
        )
        .await
    }

    pub async fn list_guild_invites(&self, guild: &str) -> Result<Vec<Invite>> {
        self.request(Method::GET, &["guilds", id(guild)?, "invites"], &[], None)
            .await
    }
}
