mod audit;
mod roles;

pub use crate::model::{AuditLog, AuditLogChange, AuditLogEntry, AuditLogOptions, AuditLogWebhook};
pub use audit::AuditLogQuery;
pub use roles::{HoistedRolePosition, RoleCreate, RoleEdit, RolePosition};

use super::{
    Method, RestClient, checked_limit, id,
    pagination::{page_stream, snowflake_order},
    patch_id, query_pairs, valid_timestamp,
};
use crate::{
    Error, Result,
    model::{Channel, Guild, Patch},
};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MfaMethod {
    Totp,
    Webauthn,
    EmailCode,
}

#[derive(Clone, Default, Serialize)]
pub struct SudoProof {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mfa_method: Option<MfaMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mfa_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webauthn_response: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webauthn_challenge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_code_ticket: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_code: Option<String>,
}

#[derive(Clone, Default, Serialize)]
pub struct GuildEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub icon: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub system_channel_id: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_channel_flags: Option<u64>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub afk_channel_id: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub afk_timeout: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_message_notifications: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mfa_level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nsfw_level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nsfw: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_warning_level: Option<u8>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub content_warning_text: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explicit_content_filter: Option<u8>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub banner: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub splash: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub embed_splash: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub splash_card_alignment: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub message_history_cutoff: Patch<String>,
    #[serde(flatten)]
    pub proof: SudoProof,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GuildListQuery<'a> {
    pub before: Option<&'a str>,
    pub after: Option<&'a str>,
    pub limit: Option<u16>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VanityUrl {
    pub code: Option<String>,
    pub uses: Option<u64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GatewayInfo {
    pub url: Option<String>,
    pub shards: u32,
    pub session_start_limit: Option<SessionStartLimit>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SessionStartLimit {
    pub total: u32,
    pub remaining: u32,
    pub reset_after: u64,
    pub max_concurrency: u32,
}

impl RestClient {
    pub async fn get_guild(&self, guild: &str) -> Result<Guild> {
        self.request(Method::GET, &["guilds", id(guild)?], &[], None)
            .await
    }

    pub async fn edit_guild(
        &self,
        guild: &str,
        edit: &GuildEdit,
        reason: Option<&str>,
    ) -> Result<Guild> {
        patch_id(&edit.system_channel_id)?;
        patch_id(&edit.afk_channel_id)?;
        if edit
            .name
            .as_deref()
            .is_some_and(|name| !name_length(name, 100))
            || [&edit.icon, &edit.banner, &edit.splash, &edit.embed_splash]
                .iter()
                .any(|patch| matches!(patch, Patch::Set(value) if value.is_empty()))
            || edit
                .afk_timeout
                .is_some_and(|value| !(60..=3600).contains(&value))
            || edit
                .default_message_notifications
                .is_some_and(|value| value > crate::model::constants::guild::NOTIFY_ONLY_MENTIONS)
            || edit
                .verification_level
                .is_some_and(|value| value > crate::model::constants::guild::VERIFICATION_HIGH)
            || edit
                .mfa_level
                .is_some_and(|value| value > crate::model::constants::guild::MFA_ELEVATED)
            || edit.nsfw_level.is_some_and(|value| !matches!(value, 0 | 3))
            || edit.content_warning_level.is_some_and(|value| value > 1)
            || matches!(&edit.content_warning_text, Patch::Set(value) if value.chars().count() > 200)
            || edit.explicit_content_filter.is_some_and(|value| {
                value > crate::model::constants::guild::EXPLICIT_FILTER_ALL_MEMBERS
            })
            || edit.splash_card_alignment.is_some_and(|value| value > 2)
            || edit
                .features
                .as_ref()
                .is_some_and(|features| features.iter().any(|feature| feature.is_empty()))
            || !valid_timestamp(&edit.message_history_cutoff)
        {
            return Err(Error::Configuration("invalid Micup guild settings"));
        }
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn guild_channels(&self, guild: &str) -> Result<Vec<Channel>> {
        self.request(Method::GET, &["guilds", id(guild)?, "channels"], &[], None)
            .await
    }

    pub async fn current_user_guilds(&self, query: GuildListQuery<'_>) -> Result<Vec<Guild>> {
        let limit = checked_limit(query.limit, 200)?;
        let pairs = query_pairs([
            ("before", query.before.map(id).transpose()?),
            ("after", query.after.map(id).transpose()?),
            ("limit", limit.as_deref()),
        ]);
        self.request(Method::GET, &["users", "@me", "guilds"], &pairs, None)
            .await
    }

    pub fn iterate_current_user_guilds(&self) -> impl Stream<Item = Result<Guild>> + '_ {
        page_stream(None, move |after| async move {
            let guilds = self
                .current_user_guilds(GuildListQuery {
                    after: after.as_deref(),
                    limit: Some(200),
                    before: None,
                })
                .await?;
            let last = (guilds.len() >= 200)
                .then(|| guilds.last().map(|guild| guild.id.as_str()))
                .flatten();
            let next = next_snowflake_cursor(last, after.as_deref(), true)?;
            Ok((guilds, next))
        })
    }

    pub async fn leave_guild(&self, guild: &str) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["users", "@me", "guilds", id(guild)?],
            None,
            None,
        )
        .await
    }

    pub async fn vanity_url(&self, guild: &str) -> Result<VanityUrl> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "vanity-url"],
            &[],
            None,
        )
        .await
    }

    pub async fn edit_vanity_url(
        &self,
        guild: &str,
        code: Option<&str>,
        reason: Option<&str>,
    ) -> Result<VanityUrl> {
        if code.is_some_and(|code| {
            !(2..=32).contains(&code.len())
                || !code
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                || !code
                    .as_bytes()
                    .last()
                    .is_some_and(u8::is_ascii_alphanumeric)
                || !code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'-'))
        }) {
            return Err(Error::Configuration("invalid Micup vanity invite code"));
        }
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "vanity-url"],
            Some(&json!({"code":code})),
            reason,
        )
        .await
    }

    pub async fn transfer_guild_ownership(
        &self,
        guild: &str,
        new_owner: &str,
        proof: &SudoProof,
        reason: Option<&str>,
    ) -> Result<Guild> {
        let mut body = serde_json::to_value(proof)?;
        body["new_owner_id"] = json!(id(new_owner)?);
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "transfer-ownership"],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn delete_own_guild_messages(&self, guild: &str, proof: &SudoProof) -> Result<()> {
        self.audited_empty(
            Method::POST,
            &[
                "users",
                "@me",
                "guilds",
                id(guild)?,
                "messages",
                "bulk-delete-mine",
            ],
            Some(&json!(proof)),
            None,
        )
        .await
    }

    pub async fn gateway_info(&self) -> Result<GatewayInfo> {
        self.request(Method::GET, &["gateway", "bot"], &[], None)
            .await
    }
}

pub(super) fn name_length(name: &str, limit: usize) -> bool {
    (1..=limit).contains(&name.chars().count())
}

pub(super) fn next_snowflake_cursor(
    last: Option<&str>,
    previous: Option<&str>,
    forward: bool,
) -> Result<Option<String>> {
    let Some(last) = last else { return Ok(None) };
    let end = snowflake_order(last)?;
    let previous = previous.map(snowflake_order).transpose()?;
    Ok(previous
        .is_none_or(|previous| {
            if forward {
                end > previous
            } else {
                end < previous
            }
        })
        .then(|| last.to_owned()))
}
