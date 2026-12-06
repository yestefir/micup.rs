//! Rich embed inputs, validation, and received metadata.

mod builder;
mod received;

pub use builder::EmbedBuilder;
pub use received::{Embed, EmbedAuthorInfo, EmbedFooterInfo, EmbedMedia, EmbedProvider};

use super::{Message, MessageBody, limits};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use url::Url;

pub use super::limits::EMBEDS as MAX_MESSAGE_EMBEDS;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct EmbedInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<EmbedField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<EmbedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<EmbedImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<EmbedFooter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<EmbedAuthor>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EmbedField {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EmbedImage {
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EmbedAuthor {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EmbedFooter {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
}

impl EmbedInput {
    pub fn validate(&self) -> Result<()> {
        if !valid_text(self.title.as_deref(), 0, limits::EMBED_TITLE)
            || !valid_text(self.description.as_deref(), 1, limits::EMBED_DESCRIPTION)
            || !valid_url(self.url.as_deref(), false)
            || self.color.is_some_and(|color| color > 0xff_ffff)
            || self
                .timestamp
                .as_deref()
                .is_some_and(|at| OffsetDateTime::parse(at, &Rfc3339).is_err())
            || self.fields.len() > limits::EMBED_FIELDS
            || self.fields.iter().any(|field| {
                !valid_text(Some(&field.name), 1, limits::EMBED_FIELD_NAME)
                    || !valid_text(Some(&field.value), 0, limits::EMBED_FIELD_VALUE)
            })
        {
            return Err(Error::Configuration(
                "invalid Micup embed text, link, color, timestamp, or field",
            ));
        }
        if [&self.image, &self.thumbnail]
            .into_iter()
            .flatten()
            .any(|image| {
                !valid_url(Some(&image.url), true)
                    || !valid_text(image.description.as_deref(), 1, limits::EMBED_DESCRIPTION)
            })
            || self.author.as_ref().is_some_and(|author| {
                !valid_text(Some(&author.name), 1, limits::EMBED_AUTHOR)
                    || !valid_url(author.url.as_deref(), false)
                    || !valid_url(author.icon_url.as_deref(), false)
            })
            || self.footer.as_ref().is_some_and(|footer| {
                !valid_text(Some(&footer.text), 1, limits::EMBED_FOOTER)
                    || !valid_url(footer.icon_url.as_deref(), false)
            })
        {
            return Err(Error::Configuration(
                "invalid Micup embed media, author, or footer",
            ));
        }
        Ok(())
    }
}

impl MessageBody {
    /// An empty slice clears all embeds when editing a message.
    pub fn with_embeds(mut self, embeds: &[EmbedInput]) -> Result<Self> {
        if embeds.len() > MAX_MESSAGE_EMBEDS {
            return Err(Error::Configuration(
                "a Micup message supports up to ten embeds",
            ));
        }
        let mut payloads = Vec::with_capacity(embeds.len());
        for embed in embeds {
            embed.validate()?;
            payloads.push(serde_json::to_value(embed)?);
        }
        self.embeds = Some(payloads);
        Ok(self)
    }
}

impl Message {
    pub fn typed_embeds(&self) -> impl Iterator<Item = Result<Embed>> + '_ {
        self.embeds
            .iter()
            .map(|embed| Ok(Embed::deserialize(embed)?))
    }
}

pub fn attachment_url(filename: &str) -> String {
    format!("attachment://{filename}")
}

fn valid_text(value: Option<&str>, min: usize, max: usize) -> bool {
    value.is_none_or(|text| (min..=max).contains(&text.chars().count()))
}

fn valid_url(value: Option<&str>, attachment: bool) -> bool {
    value.is_none_or(|url| {
        !url.is_empty()
            && url.len() <= limits::EMBED_URL
            && (Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
                || (attachment
                    && url
                        .strip_prefix("attachment://")
                        .is_some_and(|name| !name.is_empty())))
    })
}
