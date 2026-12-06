use super::{ChannelResource, GuildResource, MemberResource};
use crate::{
    Error, Result,
    model::{ImageOptions, Role},
    rest::BanOptions,
};
use url::Url;

impl GuildResource {
    pub fn icon_url(&self, options: ImageOptions) -> Option<Url> {
        self.resources.media()?.guild_icon(&self.raw, options)
    }

    pub fn banner_url(&self, options: ImageOptions) -> Option<Url> {
        self.resources.media()?.guild_banner(&self.raw, options)
    }

    pub fn member(&self, user: &str) -> Option<MemberResource> {
        let member = self
            .resources
            .guild_state(&self.id)?
            .member(&self.id, user)?;
        Some(self.resources.bind_member(&self.id, user, member))
    }

    pub async fn fetch(&self) -> Result<Self> {
        self.resources.fetch_guild(&self.id).await
    }

    pub async fn fetch_member(&self, user: &str) -> Result<MemberResource> {
        self.resources.fetch_member(&self.id, user).await
    }

    pub async fn find_members(&self, query: &str, limit: u16) -> Result<Vec<MemberResource>> {
        self.rest()
            .find_members(&self.id, query, limit)
            .await?
            .into_iter()
            .map(|member| {
                let id = member
                    .user
                    .as_ref()
                    .ok_or(Error::Configuration(
                        "Micup member search returned an entry without a user",
                    ))?
                    .id
                    .clone();
                Ok(self.resources.bind_member(&self.id, &id, member))
            })
            .collect()
    }

    pub async fn fetch_channels(&self) -> Result<Vec<ChannelResource>> {
        let channels = self.rest().guild_channels(&self.id).await?;
        Ok(channels
            .into_iter()
            .map(|mut channel| {
                channel.guild_id.get_or_insert_with(|| self.id.clone());
                self.resources.bind(channel)
            })
            .collect())
    }

    pub async fn fetch_roles(&self) -> Result<Vec<Role>> {
        self.rest().guild_roles(&self.id).await
    }

    pub async fn kick(&self, user: &str, reason: Option<&str>) -> Result<()> {
        self.rest().kick_member(&self.id, user, reason).await
    }

    pub async fn ban(&self, user: &str, options: &BanOptions, reason: Option<&str>) -> Result<()> {
        self.rest()
            .ban_member(&self.id, user, options, reason)
            .await
    }

    pub async fn unban(&self, user: &str, reason: Option<&str>) -> Result<()> {
        self.rest().unban_member(&self.id, user, reason).await
    }

    pub async fn leave(&self) -> Result<()> {
        self.rest().leave_guild(&self.id).await
    }
}
