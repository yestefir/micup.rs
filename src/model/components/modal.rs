use super::{length, set_field, valid_id};
use crate::{
    Error, Result,
    model::{Modal, limits},
};
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug)]
#[repr(u8)]
pub enum TextInputStyle {
    Short = 1,
    Paragraph = 2,
}

#[derive(Clone, Debug)]
pub struct TextInput {
    pub style: TextInputStyle,
    pub custom_id: String,
    pub label: String,
    pub placeholder: Option<String>,
    pub value: Option<String>,
    pub min_length: Option<u16>,
    pub max_length: Option<u16>,
    pub required: Option<bool>,
}

impl TextInput {
    pub fn new(style: TextInputStyle, id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            style,
            custom_id: id.into(),
            label: label.into(),
            placeholder: None,
            value: None,
            min_length: None,
            max_length: None,
            required: None,
        }
    }

    fn payload(&self) -> Result<Value> {
        let min = self.min_length.unwrap_or(0);
        let max = self.max_length.unwrap_or(limits::TEXT_INPUT_LENGTH);
        if !valid_id(&self.custom_id)
            || !(1..=limits::TEXT_INPUT_LABEL).contains(&self.label.chars().count())
            || length(self.placeholder.as_deref()) > limits::TEXT_INPUT_PROMPTS
            || !(1..=limits::TEXT_INPUT_LENGTH).contains(&max)
            || min > max
            || length(self.value.as_deref()) > usize::from(max)
        {
            return Err(Error::Configuration("invalid Micup modal text input"));
        }
        let mut payload = json!({"type":4,"style":self.style as u8,"custom_id":self.custom_id,"label":self.label});
        set_field(&mut payload, "placeholder", self.placeholder.as_ref())?;
        set_field(&mut payload, "value", self.value.as_ref())?;
        set_field(&mut payload, "min_length", self.min_length)?;
        set_field(&mut payload, "max_length", self.max_length)?;
        set_field(&mut payload, "required", self.required)?;
        Ok(payload)
    }
}

impl Modal {
    pub fn new(
        custom_id: impl Into<String>,
        title: impl Into<String>,
        inputs: &[TextInput],
    ) -> Result<Self> {
        let custom_id = custom_id.into();
        let title = title.into();
        if !valid_id(&custom_id)
            || !(1..=limits::MODAL_TITLE).contains(&title.encode_utf16().count())
            || !(1..=limits::MODAL_INPUTS).contains(&inputs.len())
        {
            return Err(Error::Configuration(
                "invalid Micup modal title, ID, or input count",
            ));
        }
        let mut ids = HashSet::new();
        let mut components = Vec::with_capacity(inputs.len());
        for input in inputs {
            if !ids.insert(&input.custom_id) {
                return Err(Error::Configuration("duplicate Micup modal input ID"));
            }
            components.push(json!({"type":1,"components":[input.payload()?]}));
        }
        Ok(Self {
            custom_id,
            title,
            components,
        })
    }
}
