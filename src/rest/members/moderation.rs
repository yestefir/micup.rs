use super::{MemberEdit, MemberSettings};
use crate::{
    Error, Result,
    model::{Member, Patch, User},
    rest::{Method, RestClient, id},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Clone, Debug, Default, Serialize)]
pub struct BanOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_message_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ban_duration_seconds: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct GuildBan {
    pub user: User,
    pub reason: Option<String>,
    pub moderator_id: Option<String>,
    pub banned_at: Option<String>,
    pub expires_at: Option<String>,
}

impl RestClient {
    pub async fn kick_member(&self, guild: &str, user: &str, reason: Option<&str>) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "members", id(user)?],
            None,
            reason,
        )
        .await
    }

    pub async fn list_bans(&self, guild: &str) -> Result<Vec<GuildBan>> {
        self.request(Method::GET, &["guilds", id(guild)?, "bans"], &[], None)
            .await
    }

    pub async fn get_ban(&self, guild: &str, user: &str) -> Result<GuildBan> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "bans", id(user)?],
            &[],
            None,
        )
        .await
    }

    pub async fn ban_member(
        &self,
        guild: &str,
        user: &str,
        ban: &BanOptions,
        reason: Option<&str>,
    ) -> Result<()> {
        if ban
            .delete_message_seconds
            .is_some_and(|seconds| seconds > 604_800)
            || ban
                .ban_duration_seconds
                .is_some_and(|seconds| seconds != 0 && !(60..=63_072_000).contains(&seconds))
            || ban
                .reason
                .as_ref()
                .is_some_and(|reason| reason.chars().count() > 512)
        {
            return Err(Error::Configuration("invalid Micup ban options"));
        }
        self.audited_empty(
            Method::PUT,
            &["guilds", id(guild)?, "bans", id(user)?],
            Some(&json!(ban)),
            reason,
        )
        .await
    }

    pub async fn unban_member(&self, guild: &str, user: &str, reason: Option<&str>) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "bans", id(user)?],
            None,
            reason,
        )
        .await
    }

    pub async fn timeout_member(
        &self,
        guild: &str,
        user: &str,
        duration: Duration,
        timeout_reason: Option<&str>,
        audit_reason: Option<&str>,
    ) -> Result<Member> {
        if duration.is_zero() || duration > Duration::from_secs(365 * 86_400) {
            return Err(Error::Configuration(
                "Micup member timeout must be between zero and 365 days",
            ));
        }
        let duration = time::Duration::try_from(duration)
            .map_err(|_| Error::Configuration("invalid Micup member timeout"))?;
        let end = OffsetDateTime::now_utc()
            .checked_add(duration)
            .and_then(|end| end.format(&Rfc3339).ok())
            .ok_or(Error::Configuration("invalid Micup member timeout"))?;
        let profile = MemberSettings {
            communication_disabled_until: Patch::Set(end),
            timeout_reason: timeout_reason.map_or(Patch::Unset, |reason| Patch::Set(reason.into())),
            ..MemberSettings::default()
        };
        self.edit_member(
            guild,
            user,
            &MemberEdit {
                profile,
                roles: None,
            },
            audit_reason,
        )
        .await
    }

    pub async fn clear_member_timeout(
        &self,
        guild: &str,
        user: &str,
        reason: Option<&str>,
    ) -> Result<Member> {
        let profile = MemberSettings {
            communication_disabled_until: Patch::Clear,
            ..MemberSettings::default()
        };
        self.edit_member(
            guild,
            user,
            &MemberEdit {
                profile,
                roles: None,
            },
            reason,
        )
        .await
    }
}
