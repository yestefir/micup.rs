use super::{ChoiceValue, CommandDefinition, CommandOption, limits, locale::is_locale_tag};
use crate::{Error, Result};
use std::collections::{BTreeMap, HashSet};
use unicode_general_category::{GeneralCategory, get_general_category};

pub(crate) fn validate_command(command: &CommandDefinition) -> Result<()> {
    let chat = command.kind == 1;
    let validate_name = |name: &str| {
        if chat {
            valid_chat_name(name)
        } else {
            nonempty_within(name, limits::COMMAND_NAME)
        }
    };
    if !validate_name(&command.name)
        || !valid_localizations(&command.name_localizations, validate_name)
        || !valid_localizations(&command.description_localizations, valid_description)
    {
        return Err(Error::Configuration(
            "invalid Micup command name or localizations",
        ));
    }
    if chat {
        if !command
            .description
            .as_deref()
            .is_some_and(valid_description)
        {
            return Err(Error::Configuration("invalid Micup command description"));
        }
        validate_options(&command.options, 0, false)?;
    } else if !matches!(command.kind, 2 | 3)
        || command
            .description
            .as_deref()
            .is_some_and(|description| !description.is_empty())
        || !command.options.is_empty()
    {
        return Err(Error::Configuration("invalid Micup context menu command"));
    }
    Ok(())
}

fn validate_options(options: &[CommandOption], depth: u8, group: bool) -> Result<()> {
    if options.len() > limits::COMMAND_OPTIONS {
        return Err(Error::Configuration("too many Micup command options"));
    }
    let structural = options.iter().any(|option| matches!(option.kind, 1 | 2));
    let mut optional_seen = false;
    let mut names = HashSet::new();
    for option in options {
        let nested = matches!(option.kind, 1 | 2);
        let required = option.required == Some(true);
        if !(1..=11).contains(&option.kind)
            || nested != structural
            || (group && option.kind != 1)
            || !valid_chat_name(&option.name)
            || !names.insert(&option.name)
            || !valid_description(&option.description)
            || !valid_localizations(&option.name_localizations, valid_chat_name)
            || !valid_localizations(&option.description_localizations, valid_description)
        {
            return Err(Error::Configuration("invalid Micup command option"));
        }
        validate_option_fields(option)?;
        if nested {
            if required
                || (option.kind == 2 && (depth != 0 || option.options.is_empty()))
                || (depth > 0 && !group)
            {
                return Err(Error::Configuration("invalid Micup subcommand structure"));
            }
            validate_options(&option.options, depth + 1, option.kind == 2)?;
        } else {
            if (required && optional_seen) || !option.options.is_empty() {
                return Err(Error::Configuration("invalid Micup command option order"));
            }
            optional_seen |= !required;
        }
    }
    Ok(())
}

fn validate_option_fields(option: &CommandOption) -> Result<()> {
    let numeric = matches!(option.kind, 4 | 10);
    let number = |value: &serde_json::Number| {
        if option.kind == 4 {
            value
                .as_i64()
                .is_some_and(|integer| integer.unsigned_abs() <= 9_007_199_254_740_991)
        } else {
            value.as_f64().is_some_and(f64::is_finite)
        }
    };
    let minimum = option.min_value.as_ref();
    let maximum = option.max_value.as_ref();
    if (!option.channel_types.is_empty() && option.kind != 7)
        || [minimum, maximum]
            .into_iter()
            .flatten()
            .any(|value| !numeric || !number(value))
        || minimum
            .zip(maximum)
            .is_some_and(|(min, max)| min.as_f64() > max.as_f64())
        || [option.min_length, option.max_length]
            .into_iter()
            .flatten()
            .any(|len| option.kind != 3 || len > 6000)
        || option
            .min_length
            .zip(option.max_length)
            .is_some_and(|(min, max)| min > max)
    {
        return Err(Error::Configuration("invalid Micup command option limits"));
    }
    if option.choices.len() > limits::COMMAND_CHOICES
        || (option.autocomplete == Some(true) && !option.choices.is_empty())
        || ((option.autocomplete == Some(true) || !option.choices.is_empty())
            && !matches!(option.kind, 3 | 4 | 10))
    {
        return Err(Error::Configuration(
            "invalid Micup command choices or autocomplete",
        ));
    }
    for choice in &option.choices {
        let value = match &choice.value {
            ChoiceValue::Text(value) => option.kind == 3 && nonempty_within(value, 100),
            ChoiceValue::Number(value) => numeric && number(value),
        };
        if !value
            || !valid_description(&choice.name)
            || !valid_localizations(&choice.name_localizations, valid_description)
        {
            return Err(Error::Configuration("invalid Micup command choice"));
        }
    }
    Ok(())
}

fn nonempty_within(text: &str, limit: usize) -> bool {
    (1..=limit).contains(&text.chars().count())
}

fn valid_description(text: &str) -> bool {
    nonempty_within(text, limits::COMMAND_DESCRIPTION)
}

fn valid_chat_name(text: &str) -> bool {
    nonempty_within(text, limits::COMMAND_NAME)
        && text.chars().all(|character| {
            matches!(character, '-' | '_')
                || matches!(
                    get_general_category(character),
                    GeneralCategory::LowercaseLetter
                        | GeneralCategory::OtherLetter
                        | GeneralCategory::DecimalNumber
                        | GeneralCategory::LetterNumber
                        | GeneralCategory::OtherNumber
                )
        })
}

fn valid_localizations(values: &BTreeMap<String, String>, validate: impl Fn(&str) -> bool) -> bool {
    values
        .iter()
        .all(|(locale, text)| is_locale_tag(locale) && validate(text))
}
