use super::{ExpressionBulkResult, ExpressionKind, bulk_size};
use crate::{
    Error, Result,
    model::{Emoji, limits},
    rest::{Method, RestClient, id},
};
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Copy, Serialize)]
pub struct EmojiInput<'a> {
    pub name: &'a str,
    pub image: &'a str,
}

impl RestClient {
    pub async fn list_emojis(&self, guild: &str) -> Result<Vec<Emoji>> {
        self.request(Method::GET, &["guilds", id(guild)?, "emojis"], &[], None)
            .await
    }

    pub async fn get_emoji(&self, guild: &str, emoji: &str) -> Result<Emoji> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "emojis", id(emoji)?],
            &[],
            None,
        )
        .await
    }

    pub async fn create_emoji(
        &self,
        guild: &str,
        input: &EmojiInput<'_>,
        reason: Option<&str>,
    ) -> Result<Emoji> {
        validate(input)?;
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "emojis"],
            Some(&json!(input)),
            reason,
        )
        .await
    }

    pub async fn create_emojis(
        &self,
        guild: &str,
        emojis: &[EmojiInput<'_>],
        reason: Option<&str>,
    ) -> Result<ExpressionBulkResult<Emoji>> {
        bulk_size(emojis.len())?;
        for emoji in emojis {
            validate(emoji)?;
        }
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "emojis", "bulk"],
            Some(&json!({"emojis":emojis})),
            reason,
        )
        .await
    }

    pub async fn clone_emoji(
        &self,
        guild: &str,
        source: &str,
        reason: Option<&str>,
    ) -> Result<Emoji> {
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "emojis", "clone"],
            Some(&json!({"source_emoji_id":id(source)?})),
            reason,
        )
        .await
    }

    pub async fn rename_emoji(
        &self,
        guild: &str,
        emoji: &str,
        name: &str,
        reason: Option<&str>,
    ) -> Result<Emoji> {
        validate_name(name)?;
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "emojis", id(emoji)?],
            Some(&json!({"name":name})),
            reason,
        )
        .await
    }

    pub async fn delete_emoji(
        &self,
        guild: &str,
        emoji: &str,
        purge: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        self.delete_expression(guild, ExpressionKind::Emojis, emoji, purge, reason)
            .await
    }
}

fn validate(input: &EmojiInput<'_>) -> Result<()> {
    validate_name(input.name)?;
    if input.image.is_empty() {
        return Err(Error::Configuration("Micup emoji requires an image"));
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<()> {
    if !(2..=limits::EMOJI_NAME).contains(&name.len())
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(Error::Configuration(
            "Micup emoji name takes 2 to 32 ASCII letters, digits or underscores",
        ));
    }
    Ok(())
}
