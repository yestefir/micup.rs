use super::{EmbedAuthor, EmbedField, EmbedFooter, EmbedImage, EmbedInput};
use crate::Result;

#[derive(Clone, Debug, Default)]
pub struct EmbedBuilder(EmbedInput);

impl EmbedBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.0.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.0.description = Some(description.into());
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.0.url = Some(url.into());
        self
    }

    pub fn color(mut self, color: u32) -> Self {
        self.0.color = Some(color);
        self
    }

    pub fn timestamp(mut self, timestamp: impl Into<String>) -> Self {
        self.0.timestamp = Some(timestamp.into());
        self
    }

    pub fn field(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
        inline: bool,
    ) -> Self {
        self.0.fields.push(EmbedField {
            name: name.into(),
            value: value.into(),
            inline: Some(inline),
        });
        self
    }

    pub fn author(mut self, author: EmbedAuthor) -> Self {
        self.0.author = Some(author);
        self
    }

    pub fn footer(mut self, footer: EmbedFooter) -> Self {
        self.0.footer = Some(footer);
        self
    }

    pub fn image(mut self, image: impl Into<EmbedImage>) -> Self {
        self.0.image = Some(image.into());
        self
    }

    pub fn thumbnail(mut self, thumbnail: impl Into<EmbedImage>) -> Self {
        self.0.thumbnail = Some(thumbnail.into());
        self
    }

    pub fn build(self) -> Result<EmbedInput> {
        self.0.validate()?;
        Ok(self.0)
    }
}

impl From<String> for EmbedImage {
    fn from(url: String) -> Self {
        Self {
            url,
            description: None,
        }
    }
}

impl From<&str> for EmbedImage {
    fn from(url: &str) -> Self {
        url.to_owned().into()
    }
}
