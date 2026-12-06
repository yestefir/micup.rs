use super::{ComponentEmoji, length, set_field, valid_id};
use crate::{Error, Result, model::limits};
use serde_json::{Value, json};
use url::Url;

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum ButtonStyle {
    Primary = 1,
    Secondary = 2,
    Success = 3,
    Danger = 4,
}

#[derive(Clone, Debug)]
enum ButtonTarget {
    CustomId { id: String, style: ButtonStyle },
    Link(String),
}

#[derive(Clone, Debug)]
pub struct Button {
    target: ButtonTarget,
    pub label: Option<String>,
    pub emoji: Option<ComponentEmoji>,
    pub disabled: Option<bool>,
}

impl Button {
    pub fn new(style: ButtonStyle, id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            target: ButtonTarget::CustomId {
                id: id.into(),
                style,
            },
            label: Some(label.into()),
            emoji: None,
            disabled: None,
        }
    }

    pub fn link(url: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            target: ButtonTarget::Link(url.into()),
            label: Some(label.into()),
            emoji: None,
            disabled: None,
        }
    }

    pub(crate) fn payload(&self) -> Result<Value> {
        let length = length(self.label.as_deref());
        if (length == 0 && self.emoji.is_none()) || length > limits::BUTTON_LABEL_LENGTH {
            return Err(Error::Configuration("invalid Micup button label"));
        }
        let mut payload = match &self.target {
            ButtonTarget::CustomId { id, style } if valid_id(id) => {
                json!({"type":2,"style":*style as u8,"custom_id":id})
            }
            ButtonTarget::Link(url)
                if Url::parse(url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) =>
            {
                json!({"type":2,"style":5,"url":url})
            }
            _ => return Err(Error::Configuration("invalid Micup button target")),
        };
        set_field(
            &mut payload,
            "label",
            self.label.as_deref().filter(|label| !label.is_empty()),
        )?;
        set_field(&mut payload, "emoji", self.emoji.as_ref())?;
        set_field(&mut payload, "disabled", self.disabled)?;
        Ok(payload)
    }
}
