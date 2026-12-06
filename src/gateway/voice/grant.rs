use serde::Deserialize;
use std::fmt;

/// A short-lived LiveKit credential. Its secrets are omitted from debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct VoiceGrant {
    pub guild_id: String,
    pub channel_id: String,
    pub connection_id: String,
    pub endpoint: String,
    pub token: String,
    pub p2p: bool,
    pub e2ee_key: Option<String>,
}

impl fmt::Debug for VoiceGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VoiceGrant")
            .field("guild_id", &self.guild_id)
            .field("channel_id", &self.channel_id)
            .field("p2p", &self.p2p)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
pub(super) struct GrantPayload {
    guild_id: String,
    channel_id: Option<String>,
    connection_id: String,
    endpoint: String,
    token: String,
    #[serde(default)]
    p2p: bool,
    e2ee_key: Option<String>,
}

impl GrantPayload {
    pub(super) fn complete(self, fallback: Option<&str>) -> Option<VoiceGrant> {
        let channel_id = self
            .channel_id
            .filter(|id| !id.is_empty())
            .or_else(|| fallback.map(str::to_owned))?;
        if !valid_id(&channel_id)
            || self.connection_id.trim().is_empty()
            || self.endpoint.trim().is_empty()
            || self.token.trim().is_empty()
        {
            return None;
        }
        Some(VoiceGrant {
            guild_id: self.guild_id,
            channel_id,
            connection_id: self.connection_id,
            endpoint: self.endpoint,
            token: self.token,
            p2p: self.p2p,
            e2ee_key: self.e2ee_key,
        })
    }
}

fn valid_id(value: &str) -> bool {
    value.len() <= 20 && crate::model::is_snowflake(value)
}
