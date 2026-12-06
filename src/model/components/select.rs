use super::{ComponentEmoji, length, set_field, valid_id};
use crate::{
    Error, Result,
    model::{is_snowflake, limits},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize)]
pub struct SelectOption {
    pub label: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub emoji: Option<ComponentEmoji>,
    #[serde(rename = "default", skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
}

impl SelectOption {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            description: None,
            emoji: None,
            selected: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum SelectKind {
    String(Vec<SelectOption>),
    User,
    Role,
    Mentionable,
    Channel(Vec<u16>),
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectDefaultKind {
    User,
    Role,
    Channel,
}

#[derive(Clone, Debug, Serialize)]
pub struct SelectDefault {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: SelectDefaultKind,
}

impl SelectDefault {
    pub fn user(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: SelectDefaultKind::User,
        }
    }

    pub fn role(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: SelectDefaultKind::Role,
        }
    }

    pub fn channel(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: SelectDefaultKind::Channel,
        }
    }
}

pub fn is_select_type(component_type: u8) -> bool {
    matches!(component_type, 3 | 5..=8)
}

#[derive(Clone, Debug)]
pub struct SelectMenu {
    pub kind: SelectKind,
    pub custom_id: String,
    pub placeholder: Option<String>,
    pub min_values: Option<u8>,
    pub max_values: Option<u8>,
    pub disabled: Option<bool>,
    pub defaults: Vec<SelectDefault>,
}

impl SelectMenu {
    pub fn new(custom_id: impl Into<String>, kind: SelectKind) -> Self {
        Self {
            custom_id: custom_id.into(),
            kind,
            placeholder: None,
            min_values: None,
            max_values: None,
            disabled: None,
            defaults: Vec::new(),
        }
    }

    pub(super) fn payload(&self) -> Result<Value> {
        let min = self.min_values.unwrap_or(1);
        let max = self.max_values.unwrap_or(1);
        if !valid_id(&self.custom_id)
            || length(self.placeholder.as_deref()) > limits::SELECT_PLACEHOLDER
            || !(1..=limits::SELECT_OPTIONS).contains(&usize::from(max))
            || min > max
        {
            return Err(Error::Configuration("invalid Micup select menu"));
        }
        let mut defaults = HashSet::new();
        if self.defaults.len() > usize::from(max)
            || self.defaults.iter().any(|value| {
                !is_snowflake(&value.id)
                    || !self.kind.accepts(value.kind)
                    || !defaults.insert((&value.id, value.kind))
            })
        {
            return Err(Error::Configuration("invalid Micup select defaults"));
        }
        let mut payload = json!({"custom_id":self.custom_id});
        let kind = match &self.kind {
            SelectKind::String(options) => {
                validate_options(options, max)?;
                payload["options"] = serde_json::to_value(options)?;
                3
            }
            SelectKind::User => 5,
            SelectKind::Role => 6,
            SelectKind::Mentionable => 7,
            SelectKind::Channel(types) => {
                if !types.is_empty() {
                    payload["channel_types"] = json!(types);
                }
                8
            }
        };
        payload["type"] = json!(kind);
        if !self.defaults.is_empty() {
            payload["default_values"] = serde_json::to_value(&self.defaults)?;
        }
        set_field(&mut payload, "placeholder", self.placeholder.as_ref())?;
        set_field(&mut payload, "min_values", self.min_values)?;
        set_field(&mut payload, "max_values", self.max_values)?;
        set_field(&mut payload, "disabled", self.disabled)?;
        Ok(payload)
    }
}

impl SelectKind {
    fn accepts(&self, kind: SelectDefaultKind) -> bool {
        use SelectDefaultKind::{Channel, Role, User};
        matches!(
            (self, kind),
            (Self::User | Self::Mentionable, User)
                | (Self::Role | Self::Mentionable, Role)
                | (Self::Channel(_), Channel)
        )
    }
}

fn validate_options(options: &[SelectOption], maximum: u8) -> Result<()> {
    let mut values = HashSet::new();
    if !(usize::from(maximum)..=limits::SELECT_OPTIONS).contains(&options.len())
        || options.iter().any(|option| {
            !(1..=limits::SELECT_OPTION_LABEL).contains(&option.label.chars().count())
                || !(1..=limits::SELECT_OPTION_VALUE).contains(&option.value.chars().count())
                || length(option.description.as_deref()) > limits::SELECT_OPTION_DESCRIPTION
                || !values.insert(&option.value)
        })
    {
        return Err(Error::Configuration(
            "invalid or duplicate Micup select option",
        ));
    }
    Ok(())
}
