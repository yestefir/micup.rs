//! Typed components for messages and modal dialogs.

mod buttons;
mod modal;
mod select;

pub use buttons::{Button, ButtonStyle};
pub use modal::{TextInput, TextInputStyle};
pub use select::{
    SelectDefault, SelectDefaultKind, SelectKind, SelectMenu, SelectOption, is_select_type,
};

use super::{MessageBody, limits};
use crate::{Error, Result};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, Serialize)]
pub struct ComponentEmoji {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub animated: Option<bool>,
}

/// A validated row containing up to five buttons or one selection menu.
#[derive(Clone, Debug)]
pub struct ActionRow(Vec<Value>);

impl ActionRow {
    pub fn buttons(buttons: &[Button]) -> Result<Self> {
        if !(1..=limits::BUTTONS_PER_ROW).contains(&buttons.len()) {
            return Err(Error::Configuration(
                "a Micup action row needs one to five buttons",
            ));
        }
        buttons
            .iter()
            .map(Button::payload)
            .collect::<Result<_>>()
            .map(Self)
    }

    pub fn select(menu: &SelectMenu) -> Result<Self> {
        Ok(Self(vec![menu.payload()?]))
    }

    /// Disables interactive controls. Link buttons still open their URLs.
    pub fn disabled(mut self) -> Self {
        for component in &mut self.0 {
            if component["type"] != 2 || component["style"] != 5 {
                component["disabled"] = Value::Bool(true);
            }
        }
        self
    }

    pub fn into_value(self) -> Value {
        json!({"type":1,"components":self.0})
    }
}

impl MessageBody {
    /// An empty list removes all components when editing a message.
    pub fn with_components(mut self, rows: Vec<ActionRow>) -> Result<Self> {
        if rows.len() > limits::ACTION_ROWS {
            return Err(Error::Configuration(
                "a Micup message supports up to five component rows",
            ));
        }
        self.components = Some(rows.into_iter().map(ActionRow::into_value).collect());
        Ok(self)
    }
}

fn valid_id(id: &str) -> bool {
    (1..=limits::CUSTOM_ID_LENGTH).contains(&id.len())
}

fn length(value: Option<&str>) -> usize {
    value.map_or(0, |value| value.chars().count())
}

fn set_field(fields: &mut Value, key: &str, value: Option<impl Serialize>) -> Result<()> {
    if let Some(value) = value {
        fields[key] = serde_json::to_value(value)?;
    }
    Ok(())
}
