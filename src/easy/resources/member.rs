use super::{GuildResource, MessageResource, Resources, UserResource};
use crate::{
    Result,
    model::{ImageOptions, Member, MessageBody, Patch, Permissions},
    rest::{BanOptions, MemberEdit, MemberSettings},
};
use std::{ops::Deref, time::Duration};
use url::Url;

/// Keeps the guild and user IDs from the lookup even when Micup omits the user object.
#[derive(Clone)]
pub struct MemberResource {
    resources: Resources,
    raw: Member,
    guild_id: String,
    user_id: String,
}

impl Resources {
    pub fn bind_member(&self, guild: &str, user: &str, mut raw: Member) -> MemberResource {
        raw.guild_id = Some(guild.to_owned());
        MemberResource {
            resources: self.clone(),
            raw,
            guild_id: guild.into(),
            user_id: user.into(),
        }
    }

    pub async fn fetch_member(&self, guild: &str, user: &str) -> Result<MemberResource> {
        self.rest()
            .get_member(guild, user)
            .await
            .map(|member| self.bind_member(guild, user, member))
    }
}

impl MemberResource {
    pub fn raw(&self) -> &Member {
        &self.raw
    }
    pub fn into_raw(self) -> Member {
        self.raw
    }
    pub fn guild_id(&self) -> &str {
        &self.guild_id
    }
    pub fn user_id(&self) -> &str {
        &self.user_id
    }

    pub fn guild(&self) -> Option<GuildResource> {
        self.resources.guild(&self.guild_id)
    }

    pub fn user(&self) -> Option<UserResource> {
        self.raw.user.clone().map(|user| self.resources.bind(user))
    }

    pub fn avatar_url(&self, options: ImageOptions) -> Option<Url> {
        self.resources
            .media()?
            .member_avatar(&self.guild_id, &self.raw, options)
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.raw.roles.iter().any(|id| id == role)
    }

    pub fn permissions(&self, channel: Option<&str>) -> Option<Permissions> {
        self.resources.guild_state(&self.guild_id)?.permissions(
            &self.guild_id,
            &self.user_id,
            channel,
        )
    }

    pub async fn fetch(&self) -> Result<Self> {
        self.resources
            .fetch_member(&self.guild_id, &self.user_id)
            .await
    }

    pub async fn send(&self, body: &MessageBody) -> Result<MessageResource> {
        self.resources
            .rest()
            .send_dm(&self.user_id, body)
            .await
            .map(|message| self.resources.bind(message))
    }

    pub async fn kick(&self, reason: Option<&str>) -> Result<()> {
        self.resources
            .rest()
            .kick_member(&self.guild_id, &self.user_id, reason)
            .await
    }

    pub async fn ban(&self, options: &BanOptions, reason: Option<&str>) -> Result<()> {
        self.resources
            .rest()
            .ban_member(&self.guild_id, &self.user_id, options, reason)
            .await
    }

    pub async fn timeout(
        &self,
        duration: Duration,
        timeout_reason: Option<&str>,
        audit_reason: Option<&str>,
    ) -> Result<Self> {
        self.resources
            .rest()
            .timeout_member(
                &self.guild_id,
                &self.user_id,
                duration,
                timeout_reason,
                audit_reason,
            )
            .await
            .map(|raw| {
                self.resources
                    .bind_member(&self.guild_id, &self.user_id, raw)
            })
    }

    pub async fn clear_timeout(&self, reason: Option<&str>) -> Result<Self> {
        self.resources
            .rest()
            .clear_member_timeout(&self.guild_id, &self.user_id, reason)
            .await
            .map(|raw| {
                self.resources
                    .bind_member(&self.guild_id, &self.user_id, raw)
            })
    }

    pub async fn add_role(&self, role: &str, reason: Option<&str>) -> Result<()> {
        self.resources
            .rest()
            .add_member_role(&self.guild_id, &self.user_id, role, reason)
            .await
    }

    pub async fn remove_role(&self, role: &str, reason: Option<&str>) -> Result<()> {
        self.resources
            .rest()
            .remove_member_role(&self.guild_id, &self.user_id, role, reason)
            .await
    }

    pub async fn set_nickname(&self, nickname: Option<&str>, reason: Option<&str>) -> Result<Self> {
        let nick = nickname.map_or(Patch::Clear, |nickname| Patch::Set(nickname.to_owned()));
        let edit = MemberEdit {
            profile: MemberSettings {
                nick,
                ..MemberSettings::default()
            },
            ..MemberEdit::default()
        };
        self.resources
            .rest()
            .edit_member(&self.guild_id, &self.user_id, &edit, reason)
            .await
            .map(|raw| {
                self.resources
                    .bind_member(&self.guild_id, &self.user_id, raw)
            })
    }
}

impl Deref for MemberResource {
    type Target = Member;
    fn deref(&self) -> &Self::Target {
        &self.raw
    }
}
