mod moderation;
mod search;

pub use moderation::{BanOptions, GuildBan};
pub use search::{
    MemberSearch, MemberSearchHit, MemberSearchPage, MemberSearchSupplemental, MemberSort,
};

use super::{
    Method, RestClient, checked_limit,
    guilds::{name_length, next_snowflake_cursor},
    id,
    pagination::page_stream,
    patch_id, query_pairs, valid_timestamp,
};
use crate::{
    Error, Result,
    model::{Member, Patch},
};
use futures_util::Stream;
use serde::Serialize;
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemberEdit {
    #[serde(flatten)]
    pub profile: MemberSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct MemberSettings {
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub nick: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mute: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deaf: Option<bool>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub communication_disabled_until: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub channel_id: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub connection_id: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub timeout_reason: Patch<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CurrentMemberEdit {
    #[serde(flatten)]
    pub profile: MemberSettings,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub avatar: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub banner: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub bio: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub pronouns: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub accent_color: Patch<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_flags: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mention_flags: Option<u64>,
}

impl RestClient {
    pub async fn get_member(&self, guild: &str, user: &str) -> Result<Member> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "members", id(user)?],
            &[],
            None,
        )
        .await
    }

    pub async fn current_member(&self, guild: &str) -> Result<Member> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "members", "@me"],
            &[],
            None,
        )
        .await
    }

    pub async fn list_members(
        &self,
        guild: &str,
        after: Option<&str>,
        limit: Option<u16>,
    ) -> Result<Vec<Member>> {
        let limit = checked_limit(limit, 1000)?;
        let query = query_pairs([
            ("after", after.map(id).transpose()?),
            ("limit", limit.as_deref()),
        ]);
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "members"],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_members<'a>(
        &'a self,
        guild: &'a str,
    ) -> impl Stream<Item = Result<Member>> + 'a {
        page_stream(None, move |after| async move {
            let members = self
                .list_members(guild, after.as_deref(), Some(1000))
                .await?;
            let last = if members.len() >= 1000 {
                members
                    .iter()
                    .rev()
                    .find_map(|member| member.user.as_ref().map(|user| user.id.as_str()))
            } else {
                None
            };
            let next = next_snowflake_cursor(last, after.as_deref(), true)?;
            Ok((members, next))
        })
    }

    pub async fn edit_member(
        &self,
        guild: &str,
        user: &str,
        edit: &MemberEdit,
        reason: Option<&str>,
    ) -> Result<Member> {
        validate_settings(&edit.profile)?;
        if let Some(roles) = &edit.roles {
            let mut unique = HashSet::new();
            for role in roles {
                if id(role)? == guild || !unique.insert(role) {
                    return Err(Error::Configuration(
                        "Micup member roles must be unique and exclude the everyone role",
                    ));
                }
            }
        }
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "members", id(user)?],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn edit_current_member(
        &self,
        guild: &str,
        edit: &CurrentMemberEdit,
        reason: Option<&str>,
    ) -> Result<Member> {
        validate_settings(&edit.profile)?;
        if [&edit.avatar, &edit.banner]
            .iter()
            .any(|patch| matches!(patch, Patch::Set(value) if value.is_empty()))
        {
            return Err(Error::Configuration("invalid Micup member image"));
        }
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "members", "@me"],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn set_nickname(
        &self,
        guild: &str,
        nickname: Option<&str>,
        reason: Option<&str>,
    ) -> Result<Member> {
        let nick = nickname.map_or(Patch::Clear, |value| Patch::Set(value.into()));
        let edit = CurrentMemberEdit {
            profile: MemberSettings {
                nick,
                ..MemberSettings::default()
            },
            ..CurrentMemberEdit::default()
        };
        self.edit_current_member(guild, &edit, reason).await
    }

    pub async fn add_member_role(
        &self,
        guild: &str,
        user: &str,
        role: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::PUT,
            &[
                "guilds",
                id(guild)?,
                "members",
                id(user)?,
                "roles",
                id(role)?,
            ],
            None,
            reason,
        )
        .await
    }

    pub async fn remove_member_role(
        &self,
        guild: &str,
        user: &str,
        role: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &[
                "guilds",
                id(guild)?,
                "members",
                id(user)?,
                "roles",
                id(role)?,
            ],
            None,
            reason,
        )
        .await
    }
}

fn validate_settings(settings: &MemberSettings) -> Result<()> {
    patch_id(&settings.channel_id)?;
    if matches!(&settings.nick, Patch::Set(name) if !name_length(name, 32))
        || matches!(&settings.timeout_reason, Patch::Set(reason) if reason.chars().count() > 512)
        || matches!(&settings.connection_id, Patch::Set(connection) if connection.is_empty())
        || !valid_timestamp(&settings.communication_disabled_until)
    {
        return Err(Error::Configuration("invalid Micup member settings"));
    }
    Ok(())
}
