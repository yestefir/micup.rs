mod emojis;
mod stickers;

pub use crate::model::Sticker;
pub use emojis::EmojiInput;
pub use stickers::{StickerEdit, StickerInput};

use super::{Method, RequestOptions, RestClient, id};
use crate::{Error, Result, model::limits};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Copy, Debug)]
pub enum ExpressionKind {
    Emojis,
    Stickers,
}

impl ExpressionKind {
    fn route(self) -> &'static str {
        match self {
            Self::Emojis => "emojis",
            Self::Stickers => "stickers",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ExpressionBulkResult<T> {
    pub success: Vec<T>,
    pub failed: Vec<ExpressionFailure>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ExpressionFailure {
    pub name: Option<String>,
    pub error: Option<String>,
    pub index: Option<u16>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ExpressionMetadata {
    pub id: String,
    pub guild_id: String,
    pub name: String,
    pub animated: bool,
    pub allow_cloning: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ExpressionSourceGuild {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub features: Vec<String>,
}

impl RestClient {
    pub async fn delete_expression(
        &self,
        guild: &str,
        kind: ExpressionKind,
        expression: &str,
        purge: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        let query: &[_] = if purge { &[("purge", "true")] } else { &[] };
        self.request_with::<Value>(
            Method::DELETE,
            &["guilds", id(guild)?, kind.route(), id(expression)?],
            None,
            RequestOptions {
                query,
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
        .map(|_| ())
    }

    pub async fn expression_source(
        &self,
        kind: ExpressionKind,
        expression: &str,
    ) -> Result<ExpressionSourceGuild> {
        self.request(
            Method::GET,
            &[kind.route(), id(expression)?, "source"],
            &[],
            None,
        )
        .await
    }

    pub async fn expression_metadata(
        &self,
        kind: ExpressionKind,
        expression: &str,
    ) -> Result<ExpressionMetadata> {
        self.request(
            Method::GET,
            &[kind.route(), id(expression)?, "metadata"],
            &[],
            None,
        )
        .await
    }
}

fn bulk_size(size: usize) -> Result<()> {
    if (1..=limits::BULK_EXPRESSIONS).contains(&size) {
        Ok(())
    } else {
        Err(Error::Configuration(
            "Micup bulk expressions take 1 to 50 items",
        ))
    }
}
