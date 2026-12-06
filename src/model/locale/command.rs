use super::{LocaleError, MessageCatalog, Translations, normalize_locale};
use crate::model::{ChoiceValue, CommandDefinition, CommandOption};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalizeOptions<'a> {
    pub prefix: Option<&'a str>,
    pub strict: bool,
}

impl MessageCatalog {
    /// Applies translations to a copy, preserving explicitly configured locales.
    pub fn localize_command(
        &self,
        command: &CommandDefinition,
        options: LocalizeOptions<'_>,
    ) -> Result<CommandDefinition, LocaleError> {
        let mut localized = command.clone();
        let root = options.prefix.unwrap_or(&command.name);
        self.add_text(
            &format!("{root}.name"),
            Some(&command.name),
            &mut localized.name_localizations,
            options.strict,
        )?;
        if command.kind == 1 {
            self.add_text(
                &format!("{root}.description"),
                command.description.as_deref(),
                &mut localized.description_localizations,
                options.strict,
            )?;
        }
        for option in &mut localized.options {
            self.localize_option(option, root, options.strict)?;
        }
        Ok(localized)
    }

    pub fn localize_commands(
        &self,
        commands: &[CommandDefinition],
        strict: bool,
    ) -> Result<Vec<CommandDefinition>, LocaleError> {
        commands
            .iter()
            .map(|command| {
                self.localize_command(
                    command,
                    LocalizeOptions {
                        strict,
                        prefix: None,
                    },
                )
            })
            .collect()
    }

    fn localize_option(
        &self,
        option: &mut CommandOption,
        parent: &str,
        strict: bool,
    ) -> Result<(), LocaleError> {
        let path = format!("{parent}.{}", option.name);
        self.add_text(
            &format!("{path}.name"),
            Some(&option.name),
            &mut option.name_localizations,
            strict,
        )?;
        self.add_text(
            &format!("{path}.description"),
            Some(&option.description),
            &mut option.description_localizations,
            strict,
        )?;
        for choice in &mut option.choices {
            let key = match &choice.value {
                ChoiceValue::Text(value) => format!("{path}.choice.{value}"),
                ChoiceValue::Number(value) => {
                    let number = value.to_string();
                    format!(
                        "{path}.choice.{}",
                        number.strip_suffix(".0").unwrap_or(&number)
                    )
                }
            };
            self.add_text(
                &key,
                Some(&choice.name),
                &mut choice.name_localizations,
                strict,
            )?;
        }
        for child in &mut option.options {
            self.localize_option(child, &path, strict)?;
        }
        Ok(())
    }

    fn add_text(
        &self,
        key: &str,
        current: Option<&str>,
        localizations: &mut Translations,
        strict: bool,
    ) -> Result<(), LocaleError> {
        if strict
            && self.contains(key)
            && current.is_some_and(|text| text != self.text_in(None, key))
        {
            return Err(LocaleError::CommandTextMismatch(key.to_owned()));
        }
        let existing: HashSet<_> = localizations
            .keys()
            .map(|locale| normalize_locale(locale))
            .collect();
        localizations.extend(
            self.localizations(key)
                .into_iter()
                .filter(|(locale, _)| !existing.contains(&normalize_locale(locale))),
        );
        Ok(())
    }
}
