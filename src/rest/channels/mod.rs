mod settings;

pub use settings::{ChannelEdit, GuildChannelType};
pub(super) use settings::{valid_archive_duration, valid_slowmode, validate_forum_emoji};
use settings::{validate_channel, validate_overwrite};

use super::{Method, RestClient, SudoProof, id, patch_id, query_pairs};
use crate::{
    Error, Result,
    model::{Channel, Patch, PermissionOverwrite, limits, vec_or_default},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize)]
pub struct ChannelPosition {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub parent_id: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub preceding_sibling_id: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_permissions: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FollowedChannel {
    pub channel_id: String,
    pub webhook_id: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FollowerStats {
    pub channel_count: u64,
    pub guild_count: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CrosspostSource {
    pub guild: CrosspostSourceGuild,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CrosspostSourceGuild {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub description: Option<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub features: Vec<String>,
    #[serde(default, deserialize_with = "vec_or_default")]
    pub badge_ids: Vec<String>,
    pub approximate_member_count: Option<u64>,
    pub approximate_presence_count: Option<u64>,
    pub discoverable: bool,
    #[serde(flatten)]
    pub extra: std::collections::BTreeMap<String, serde_json::Value>,
}

impl RestClient {
    pub async fn get_channel(&self, channel: &str) -> Result<Channel> {
        self.get_channel_as(channel).await
    }

    pub(crate) async fn get_channel_as<T: DeserializeOwned>(&self, channel: &str) -> Result<T> {
        self.request(Method::GET, &["channels", id(channel)?], &[], None)
            .await
    }

    pub async fn create_channel(
        &self,
        guild: &str,
        edit: &ChannelEdit,
        reason: Option<&str>,
    ) -> Result<Channel> {
        if edit.name.is_none()
            || edit.kind.is_none()
            || !edit.rtc_region.is_unset()
            || edit.rtc_p2p.is_some()
        {
            return Err(Error::Configuration(
                "a new Micup channel needs a name and type; edit voice region after creation",
            ));
        }
        validate_channel(edit)?;
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "channels"],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn edit_channel(
        &self,
        channel: &str,
        edit: &ChannelEdit,
        reason: Option<&str>,
    ) -> Result<Channel> {
        validate_channel(edit)?;
        let body = serde_json::to_value(edit)?;
        if body.as_object().is_some_and(|body| body.is_empty()) {
            return Err(Error::Configuration("Micup channel edit has no changes"));
        }
        self.audited(
            Method::PATCH,
            &["channels", id(channel)?],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn delete_channel(&self, channel: &str, reason: Option<&str>) -> Result<()> {
        self.audited_empty(Method::DELETE, &["channels", id(channel)?], None, reason)
            .await
    }

    pub async fn move_channels(&self, guild: &str, positions: &[ChannelPosition]) -> Result<()> {
        if !(1..=limits::CHANNEL_POSITIONS).contains(&positions.len()) {
            return Err(Error::Configuration(
                "provide 1 to 500 Micup channel positions",
            ));
        }
        let mut seen = HashSet::new();
        for position in positions {
            if !seen.insert(id(&position.id)?) {
                return Err(Error::Configuration("duplicate Micup channel position"));
            }
            patch_id(&position.parent_id)?;
            patch_id(&position.preceding_sibling_id)?;
        }
        self.audited_empty(
            Method::PATCH,
            &["guilds", id(guild)?, "channels"],
            Some(&json!(positions)),
            None,
        )
        .await
    }

    pub async fn set_channel_permission(
        &self,
        channel: &str,
        overwrite: &PermissionOverwrite,
        reason: Option<&str>,
    ) -> Result<()> {
        validate_overwrite(overwrite)?;
        self.audited_empty(
            Method::PUT,
            &["channels", id(channel)?, "permissions", &overwrite.id],
            Some(&json!({"type":overwrite.kind,"allow":overwrite.allow,"deny":overwrite.deny})),
            reason,
        )
        .await
    }

    pub async fn delete_channel_permission(
        &self,
        channel: &str,
        overwrite: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["channels", id(channel)?, "permissions", id(overwrite)?],
            None,
            reason,
        )
        .await
    }

    pub async fn follow_channel(
        &self,
        announcement: &str,
        target: &str,
        reason: Option<&str>,
    ) -> Result<FollowedChannel> {
        self.audited(
            Method::POST,
            &["channels", id(announcement)?, "followers"],
            Some(&json!({"webhook_channel_id":id(target)?})),
            reason,
        )
        .await
    }

    pub async fn follower_stats(&self, channel: &str) -> Result<FollowerStats> {
        self.request(
            Method::GET,
            &["channels", id(channel)?, "follower-stats"],
            &[],
            None,
        )
        .await
    }

    pub async fn crosspost_source(&self, channel: &str, message: &str) -> Result<CrosspostSource> {
        self.request(
            Method::GET,
            &[
                "channels",
                id(channel)?,
                "messages",
                id(message)?,
                "crosspost-source",
            ],
            &[],
            None,
        )
        .await
    }

    pub async fn add_channel_recipient(&self, channel: &str, user: &str) -> Result<()> {
        self.audited_empty(
            Method::PUT,
            &["channels", id(channel)?, "recipients", id(user)?],
            None,
            None,
        )
        .await
    }

    pub async fn remove_channel_recipient(
        &self,
        channel: &str,
        user: &str,
        silent: Option<bool>,
    ) -> Result<()> {
        let silent = silent.map(|silent| if silent { "true" } else { "false" });
        self.request::<serde_json::Value>(
            Method::DELETE,
            &["channels", id(channel)?, "recipients", id(user)?],
            &query_pairs([("silent", silent)]),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_own_channel_messages(
        &self,
        channel: &str,
        proof: &SudoProof,
    ) -> Result<()> {
        self.audited_empty(
            Method::POST,
            &["channels", id(channel)?, "messages", "bulk-delete-mine"],
            Some(&json!(proof)),
            None,
        )
        .await
    }
}
