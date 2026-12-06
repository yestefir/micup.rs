use super::{MessageFile, Method, RequestOptions, RestClient, attachments::MessagePayload, id};
use crate::{
    Error, Result,
    model::{CommandChoice, Interaction, Message, MessageBody, MessageFlags, Modal, limits},
};
use serde_json::{Value, json};

impl RestClient {
    pub async fn respond(&self, interaction: &Interaction, message: &MessageBody) -> Result<()> {
        self.interaction_callback(
            interaction,
            4,
            Some(&MessagePayload::new(message, &[])?.json),
        )
        .await
    }

    pub async fn defer(&self, interaction: &Interaction, ephemeral: bool) -> Result<()> {
        let data = ephemeral.then(|| json!({ "flags": MessageFlags::EPHEMERAL.bits() }));
        self.interaction_callback(interaction, 5, data.as_ref())
            .await
    }

    pub async fn follow_up(
        &self,
        interaction: &Interaction,
        message: &MessageBody,
    ) -> Result<Message> {
        self.follow_up_with_files(interaction, message, &[]).await
    }

    pub async fn follow_up_with_files(
        &self,
        interaction: &Interaction,
        message: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        let payload = MessagePayload::new(message, files)?;
        self.request_payload(
            Method::POST,
            &[
                "webhooks",
                id(&interaction.application_id)?,
                token(interaction)?,
            ],
            RequestOptions::default(),
            |request| payload.apply(request),
        )
        .await
    }

    /// Sends a raw callback for a command, component, modal, or autocomplete interaction.
    pub async fn interaction_callback(
        &self,
        interaction: &Interaction,
        kind: u8,
        data: Option<&Value>,
    ) -> Result<()> {
        let mut body = json!({ "type": kind });
        if let Some(data) = data {
            body["data"] = data.clone();
        }
        self.request::<Value>(
            Method::POST,
            &[
                "interactions",
                id(&interaction.id)?,
                token(interaction)?,
                "callback",
            ],
            &[],
            Some(&body),
        )
        .await
        .map(|_| ())
    }

    pub async fn defer_update(&self, interaction: &Interaction) -> Result<()> {
        require_component(interaction)?;
        self.interaction_callback(interaction, 6, None).await
    }

    pub async fn update_component_message(
        &self,
        interaction: &Interaction,
        body: &MessageBody,
    ) -> Result<()> {
        require_component(interaction)?;
        if !body.uploads.is_empty()
            || body
                .attachments
                .as_ref()
                .is_some_and(|files| !files.is_empty())
        {
            return Err(Error::Configuration(
                "Micup component callbacks cannot carry files",
            ));
        }
        let payload = MessagePayload::new(body, &[])?;
        self.interaction_callback(interaction, 7, Some(&payload.json))
            .await
    }

    pub async fn autocomplete(
        &self,
        interaction: &Interaction,
        choices: &[CommandChoice],
    ) -> Result<()> {
        if interaction.kind != 4 || choices.len() > limits::COMMAND_CHOICES {
            return Err(Error::Configuration("invalid Micup autocomplete response"));
        }
        self.interaction_callback(interaction, 8, Some(&json!({"choices":choices})))
            .await
    }

    pub async fn show_modal(&self, interaction: &Interaction, modal: &Modal) -> Result<()> {
        if !matches!(interaction.kind, 2 | 3)
            || !(1..=limits::CUSTOM_ID_LENGTH).contains(&modal.custom_id.encode_utf16().count())
            || !(1..=limits::MODAL_TITLE).contains(&modal.title.encode_utf16().count())
            || !(1..=limits::MODAL_INPUTS).contains(&modal.components.len())
        {
            return Err(Error::Configuration("invalid Micup modal response"));
        }
        self.interaction_callback(interaction, 9, Some(&json!(modal)))
            .await
    }

    pub async fn get_interaction_response(&self, interaction: &Interaction) -> Result<Message> {
        self.request(
            Method::GET,
            &message_path(interaction, "@original")?,
            &[],
            None,
        )
        .await
    }

    pub async fn edit_interaction_response(
        &self,
        interaction: &Interaction,
        body: &MessageBody,
    ) -> Result<Message> {
        self.edit_interaction_response_with_files(interaction, body, &[])
            .await
    }

    pub async fn edit_interaction_response_with_files(
        &self,
        interaction: &Interaction,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        self.edit_interaction_message(interaction, "@original", body, files)
            .await
    }

    pub async fn delete_interaction_response(&self, interaction: &Interaction) -> Result<()> {
        self.delete_interaction_message(interaction, "@original")
            .await
    }

    pub async fn get_follow_up(&self, interaction: &Interaction, message: &str) -> Result<Message> {
        self.request(
            Method::GET,
            &message_path(interaction, id(message)?)?,
            &[],
            None,
        )
        .await
    }

    pub async fn edit_follow_up(
        &self,
        interaction: &Interaction,
        message: &str,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        self.edit_interaction_message(interaction, id(message)?, body, files)
            .await
    }

    pub async fn delete_follow_up(&self, interaction: &Interaction, message: &str) -> Result<()> {
        self.delete_interaction_message(interaction, id(message)?)
            .await
    }

    async fn edit_interaction_message(
        &self,
        interaction: &Interaction,
        message: &str,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        let payload = MessagePayload::new(body, files)?;
        self.request_payload(
            Method::PATCH,
            &message_path(interaction, message)?,
            RequestOptions::default(),
            |request| payload.apply(request),
        )
        .await
    }

    async fn delete_interaction_message(
        &self,
        interaction: &Interaction,
        message: &str,
    ) -> Result<()> {
        self.request::<Value>(
            Method::DELETE,
            &message_path(interaction, message)?,
            &[],
            None,
        )
        .await
        .map(|_| ())
    }
}

fn message_path<'a>(interaction: &'a Interaction, message: &'a str) -> Result<[&'a str; 5]> {
    Ok([
        "webhooks",
        id(&interaction.application_id)?,
        token(interaction)?,
        "messages",
        message,
    ])
}

fn token(interaction: &Interaction) -> Result<&str> {
    match interaction.token.as_str() {
        "" | "." | ".." => Err(Error::Configuration(
            "a Micup interaction token is required",
        )),
        token => Ok(token),
    }
}

fn require_component(interaction: &Interaction) -> Result<()> {
    if interaction.kind == 3 {
        Ok(())
    } else {
        Err(Error::Configuration(
            "Micup interaction must be a component",
        ))
    }
}
