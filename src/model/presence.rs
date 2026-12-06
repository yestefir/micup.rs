use super::limits;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PresenceStatus {
    #[default]
    Online,
    Idle,
    Dnd,
    Invisible,
    Offline,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CustomStatus {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji_animated: Option<bool>,
}

impl CustomStatus {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: Some(text.into()),
            ..Self::default()
        }
    }

    fn validate(&self, now: OffsetDateTime) -> Result<()> {
        let text = self.text.as_deref().unwrap_or_default();
        let emoji = self.emoji_name.as_deref().unwrap_or_default();
        let id = self.emoji_id.as_deref().unwrap_or_default();
        if (text.is_empty() && emoji.is_empty() && id.is_empty())
            || text.encode_utf16().count() > limits::CUSTOM_STATUS_TEXT
            || emoji.encode_utf16().count() > limits::CUSTOM_STATUS_EMOJI
            || (!id.is_empty() && !super::is_snowflake(id))
        {
            return Err(Error::Configuration(
                "invalid Micup custom status text or emoji",
            ));
        }
        if let Some(expires) = self.expires_at.as_deref()
            && OffsetDateTime::parse(expires, &Rfc3339).map_or(true, |at| at <= now)
        {
            return Err(Error::Configuration(
                "Micup custom status expiry must be a future RFC 3339 timestamp",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Presence {
    pub status: PresenceStatus,
    #[serde(default)]
    pub afk: bool,
    #[serde(default)]
    pub mobile: bool,
    pub custom_status: Option<CustomStatus>,
}

impl Presence {
    pub(crate) fn normalize(mut self) -> Result<Self> {
        if let Some(custom) = &self.custom_status {
            custom.validate(OffsetDateTime::now_utc())?;
        }
        if self.status == PresenceStatus::Offline {
            self.status = PresenceStatus::Invisible;
        }
        Ok(self)
    }

    pub(crate) fn active(mut self) -> Self {
        if self
            .custom_status
            .as_ref()
            .and_then(|custom| custom.expires_at.as_deref())
            .and_then(|expires| OffsetDateTime::parse(expires, &Rfc3339).ok())
            .is_some_and(|at| at <= OffsetDateTime::now_utc())
        {
            self.custom_status = None;
        }
        self
    }
}
