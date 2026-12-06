use super::{MessageBody, is_snowflake};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MentionKind {
    Users,
    Roles,
    Everyone,
}

/// An empty policy disables mention parsing. Omitting the policy uses the server default.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AllowedMentions {
    #[serde(default)]
    pub parse: Vec<MentionKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replied_user: Option<bool>,
}

impl AllowedMentions {
    pub fn validate(&self) -> Result<()> {
        let mut kinds = HashSet::new();
        if self.parse.iter().any(|kind| !kinds.insert(kind))
            || [&self.users, &self.roles]
                .into_iter()
                .flatten()
                .flatten()
                .any(|id| !is_snowflake(id))
        {
            return Err(Error::Configuration("invalid Micup allowed mentions"));
        }
        Ok(())
    }

    pub(crate) fn normalize(raw: &Value) -> Result<Value> {
        let mentions = Self::deserialize(raw)?;
        mentions.validate()?;
        Ok(serde_json::to_value(mentions)?)
    }
}

impl MessageBody {
    pub fn with_allowed_mentions(mut self, mentions: AllowedMentions) -> Result<Self> {
        mentions.validate()?;
        self.allowed_mentions = Some(serde_json::to_value(mentions)?);
        Ok(self)
    }
}
