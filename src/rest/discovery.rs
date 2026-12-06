use super::{Method, RestClient, id};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use unicode_general_category::{GeneralCategory, get_general_category};

#[derive(Clone, Debug, Serialize)]
pub struct DiscoveryApplicationInput {
    pub description: String,
    pub category_type: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_tags: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct DiscoveryApplicationEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category_type: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_tags: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DiscoveryApplication {
    pub guild_id: String,
    pub status: String,
    pub description: String,
    pub category_type: u8,
    pub primary_language: Option<String>,
    pub custom_tags: Vec<String>,
    pub applied_at: String,
    pub reviewed_at: Option<String>,
    pub review_reason: Option<String>,
    pub removed_at: Option<String>,
    pub removal_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DiscoveryStatus {
    pub application: Option<DiscoveryApplication>,
    pub eligible: bool,
    pub min_member_count: u64,
}

impl RestClient {
    pub async fn guild_discovery_status(&self, guild: &str) -> Result<DiscoveryStatus> {
        self.request(Method::GET, &["guilds", id(guild)?, "discovery"], &[], None)
            .await
    }

    pub async fn apply_guild_discovery(
        &self,
        guild: &str,
        input: &DiscoveryApplicationInput,
    ) -> Result<DiscoveryApplication> {
        validate(
            Some(&input.description),
            Some(input.category_type),
            input.primary_language.as_deref(),
            input.custom_tags.as_deref(),
        )?;
        self.request(
            Method::POST,
            &["guilds", id(guild)?, "discovery"],
            &[],
            Some(&json!(input)),
        )
        .await
    }

    pub async fn edit_guild_discovery(
        &self,
        guild: &str,
        edit: &DiscoveryApplicationEdit,
    ) -> Result<DiscoveryApplication> {
        validate(
            edit.description.as_deref(),
            edit.category_type,
            edit.primary_language.as_deref(),
            edit.custom_tags.as_deref(),
        )?;
        let body = serde_json::to_value(edit)?;
        if body.as_object().is_some_and(|body| body.is_empty()) {
            return Err(Error::Configuration("Micup discovery edit has no changes"));
        }
        self.request(
            Method::PATCH,
            &["guilds", id(guild)?, "discovery"],
            &[],
            Some(&body),
        )
        .await
    }

    pub async fn withdraw_guild_discovery(&self, guild: &str) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "discovery"],
            None,
            None,
        )
        .await
    }
}

const LANGUAGES: &[&str] = &[
    "ar", "bg", "cs", "da", "de", "el", "en-US", "es-ES", "es-419", "fi", "fr", "he", "hi", "hr",
    "hu", "id", "it", "ja", "ko", "lt", "nl", "no", "pl", "pt-BR", "ro", "ru", "sv-SE", "th", "tr",
    "uk", "vi", "zh-CN", "zh-TW",
];

fn validate(
    description: Option<&str>,
    category: Option<u8>,
    language: Option<&str>,
    tags: Option<&[String]>,
) -> Result<()> {
    if description.is_some_and(|text| !(10..=300).contains(&text.chars().count())) {
        return Err(Error::Configuration(
            "Micup discovery description takes 10 to 300 characters",
        ));
    }
    if category.is_some_and(|category| category > 8)
        || language.is_some_and(|language| !LANGUAGES.contains(&language))
    {
        return Err(Error::Configuration(
            "invalid Micup discovery category or language",
        ));
    }
    if tags.is_some_and(|tags| {
        tags.len() > 10
            || tags.iter().any(|tag| {
                let tag = tag.trim();
                !(2..=30).contains(&tag.chars().count())
                    || !tag.chars().next().is_some_and(letter_or_number)
                    || !tag
                        .chars()
                        .all(|c| letter_or_number(c) || matches!(c, ' ' | '_' | '+' | '&' | '-'))
            })
    }) {
        return Err(Error::Configuration("invalid Micup discovery tags"));
    }
    Ok(())
}

fn letter_or_number(character: char) -> bool {
    use GeneralCategory::{
        DecimalNumber, LetterNumber, LowercaseLetter, ModifierLetter, OtherLetter, OtherNumber,
        TitlecaseLetter, UppercaseLetter,
    };
    matches!(
        get_general_category(character),
        UppercaseLetter
            | LowercaseLetter
            | TitlecaseLetter
            | ModifierLetter
            | OtherLetter
            | DecimalNumber
            | LetterNumber
            | OtherNumber
    )
}
