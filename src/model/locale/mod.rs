//! Message catalogs and translations for command registration.

mod command;
mod format;

pub use command::LocalizeOptions;

use super::Interaction;
use serde_json::Value;
use std::{borrow::Cow, collections::BTreeMap};

pub type Translations = BTreeMap<String, String>;
pub type LocalizedMessages = BTreeMap<String, Translations>;

#[derive(Debug, thiserror::Error)]
pub enum LocaleError {
    #[error("invalid Micup locale tag {0:?}")]
    InvalidTag(String),
    #[error("duplicate Micup locale {0:?}")]
    DuplicateLocale(String),
    #[error("fallback locale {0:?} has no messages")]
    MissingFallback(String),
    #[error("message {key:?} in {locale:?} is absent from the fallback locale")]
    MissingFallbackKey { locale: String, key: String },
    #[error("command text differs from the fallback translation for {0:?}")]
    CommandTextMismatch(String),
}

#[derive(Clone, Debug)]
pub struct MessageCatalog {
    messages: LocalizedMessages,
    normalized: BTreeMap<String, String>,
    fallback: String,
}

impl MessageCatalog {
    pub fn new(fallback: &str, messages: LocalizedMessages) -> Result<Self, LocaleError> {
        let mut normalized = BTreeMap::new();
        for locale in messages.keys() {
            let equivalent = normalize_locale(locale);
            if !valid_normalized_tag(&equivalent) {
                return Err(LocaleError::InvalidTag(locale.clone()));
            }
            if normalized.insert(equivalent, locale.clone()).is_some() {
                return Err(LocaleError::DuplicateLocale(locale.clone()));
            }
        }
        let fallback = normalized
            .get(&normalize_locale(fallback))
            .cloned()
            .ok_or_else(|| LocaleError::MissingFallback(fallback.to_owned()))?;
        for (locale, translations) in &messages {
            if let Some(key) = translations
                .keys()
                .find(|key| !messages[&fallback].contains_key(*key))
            {
                return Err(LocaleError::MissingFallbackKey {
                    locale: locale.clone(),
                    key: key.clone(),
                });
            }
        }
        Ok(Self {
            messages,
            normalized,
            fallback,
        })
    }

    pub fn fallback(&self) -> &str {
        &self.fallback
    }

    pub fn locales(&self) -> impl ExactSizeIterator<Item = &str> {
        self.messages.keys().map(String::as_str)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.messages[&self.fallback].contains_key(key)
    }

    pub fn resolve(&self, locale: &str) -> Option<&str> {
        let locale = normalize_locale(locale);
        let language = locale.split('-').next()?;
        let in_language = |tag: &str| {
            tag.strip_prefix(language)
                .is_some_and(|rest| rest.starts_with('-'))
        };
        self.normalized
            .get(&locale)
            .or_else(|| self.normalized.get(language))
            .map(String::as_str)
            .or_else(|| {
                self.locales()
                    .find(|tag| in_language(&normalize_locale(tag)))
            })
    }

    pub fn text_in<'a>(&'a self, locale: Option<&str>, key: &'a str) -> &'a str {
        locale
            .and_then(|tag| self.resolve(tag))
            .and_then(|tag| self.messages[tag].get(key))
            .or_else(|| self.messages[&self.fallback].get(key))
            .map_or(key, String::as_str)
    }

    pub fn text<'a>(&'a self, interaction: &Interaction, key: &'a str) -> &'a str {
        self.text_in(interaction_locale(interaction), key)
    }

    /// Substitutes common `%s`, `%v`, `%d`, `%i`, `%f`, `%j` and `%%` placeholders.
    pub fn format_in<'a>(
        &'a self,
        locale: Option<&str>,
        key: &'a str,
        values: &[Value],
    ) -> Cow<'a, str> {
        let text = self.text_in(locale, key);
        if values.is_empty() {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(format::interpolate(text, values))
        }
    }

    pub fn format<'a>(
        &'a self,
        interaction: &Interaction,
        key: &'a str,
        values: &[Value],
    ) -> Cow<'a, str> {
        self.format_in(interaction_locale(interaction), key, values)
    }

    pub fn localizations(&self, key: &str) -> Translations {
        self.messages
            .iter()
            .filter(|(locale, _)| *locale != &self.fallback)
            .filter_map(|(locale, texts)| Some((locale.clone(), texts.get(key)?.clone())))
            .collect()
    }
}

pub fn normalize_locale(locale: &str) -> String {
    locale.trim().replace('_', "-").to_ascii_lowercase()
}

pub fn is_locale_tag(locale: &str) -> bool {
    valid_normalized_tag(&normalize_locale(locale))
}

fn valid_normalized_tag(normalized: &str) -> bool {
    let mut segments = normalized.split('-');
    segments.next().is_some_and(|first| {
        (2..=3).contains(&first.len()) && first.bytes().all(|byte| byte.is_ascii_lowercase())
    }) && segments.all(|part| {
        (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    })
}

fn interaction_locale(interaction: &Interaction) -> Option<&str> {
    interaction
        .locale
        .as_deref()
        .filter(|tag| !tag.is_empty())
        .or(interaction.guild_locale.as_deref())
}
