use super::{ExpressionBulkResult, ExpressionKind, bulk_size};
use crate::{
    Error, Result,
    model::{Patch, Sticker, limits},
    rest::{Method, RestClient, guilds::name_length, id},
};
use serde::Serialize;
use serde_json::json;

#[derive(Clone, Serialize)]
pub struct StickerInput<'a> {
    pub name: &'a str,
    pub image: &'a str,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub description: Patch<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<&'a [&'a str]>,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct StickerEdit<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub tags: &'a [&'a str],
}

impl RestClient {
    pub async fn list_stickers(&self, guild: &str) -> Result<Vec<Sticker>> {
        self.request(Method::GET, &["guilds", id(guild)?, "stickers"], &[], None)
            .await
    }

    pub async fn get_sticker(&self, guild: &str, sticker: &str) -> Result<Sticker> {
        self.request(
            Method::GET,
            &["guilds", id(guild)?, "stickers", id(sticker)?],
            &[],
            None,
        )
        .await
    }

    pub async fn create_sticker(
        &self,
        guild: &str,
        input: &StickerInput<'_>,
        reason: Option<&str>,
    ) -> Result<Sticker> {
        validate_input(input)?;
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "stickers"],
            Some(&json!(input)),
            reason,
        )
        .await
    }

    pub async fn create_stickers(
        &self,
        guild: &str,
        stickers: &[StickerInput<'_>],
        reason: Option<&str>,
    ) -> Result<ExpressionBulkResult<Sticker>> {
        bulk_size(stickers.len())?;
        for sticker in stickers {
            validate_input(sticker)?;
        }
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "stickers", "bulk"],
            Some(&json!({"stickers":stickers})),
            reason,
        )
        .await
    }

    pub async fn clone_sticker(
        &self,
        guild: &str,
        source: &str,
        reason: Option<&str>,
    ) -> Result<Sticker> {
        self.audited(
            Method::POST,
            &["guilds", id(guild)?, "stickers", "clone"],
            Some(&json!({"source_sticker_id":id(source)?})),
            reason,
        )
        .await
    }

    pub async fn edit_sticker(
        &self,
        guild: &str,
        sticker: &str,
        edit: &StickerEdit<'_>,
        reason: Option<&str>,
    ) -> Result<Sticker> {
        validate_text(edit.name, edit.description, edit.tags)?;
        self.audited(
            Method::PATCH,
            &["guilds", id(guild)?, "stickers", id(sticker)?],
            Some(&json!(edit)),
            reason,
        )
        .await
    }

    pub async fn delete_sticker(
        &self,
        guild: &str,
        sticker: &str,
        purge: bool,
        reason: Option<&str>,
    ) -> Result<()> {
        self.delete_expression(guild, ExpressionKind::Stickers, sticker, purge, reason)
            .await
    }
}

fn validate_input(input: &StickerInput<'_>) -> Result<()> {
    if input.image.is_empty() {
        return Err(Error::Configuration("Micup sticker requires an image"));
    }
    let description = match &input.description {
        Patch::Set(value) => Some(*value),
        _ => None,
    };
    validate_text(input.name, description, input.tags.unwrap_or_default())
}

fn validate_text(name: &str, description: Option<&str>, tags: &[&str]) -> Result<()> {
    if !(2..=limits::STICKER_NAME).contains(&name.chars().count())
        || description.is_some_and(|text| !name_length(text, 500))
        || tags.len() > 10
        || tags.iter().any(|tag| !name_length(tag, 30))
    {
        return Err(Error::Configuration(
            "invalid Micup sticker name, description or tags",
        ));
    }
    Ok(())
}
