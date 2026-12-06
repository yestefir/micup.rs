//! Interaction callbacks with acknowledgement tracking.

use crate::{
    Error, RestClient, Result,
    model::{CommandChoice, Interaction, Message, MessageBody, MessageFlags, Modal},
    rest::MessageFile,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ReplyState {
    #[default]
    Fresh = 0,
    Deferred = 1,
    Replied = 2,
    /// Autocomplete and modal callbacks acknowledge without creating a message.
    Acknowledged = 3,
}

impl ReplyState {
    fn from_byte(value: u8) -> Self {
        match value {
            1 => Self::Deferred,
            2 => Self::Replied,
            3 => Self::Acknowledged,
            _ => Self::Fresh,
        }
    }
}

pub struct InteractionContext {
    rest: RestClient,
    interaction: Interaction,
    state: std::sync::Arc<std::sync::atomic::AtomicU8>,
}

impl RestClient {
    pub fn interaction(&self, interaction: Interaction) -> InteractionContext {
        InteractionContext {
            rest: self.clone(),
            interaction,
            state: std::sync::Arc::default(),
        }
    }
}

impl InteractionContext {
    pub(crate) fn tracking_clone(&self) -> Self {
        Self {
            rest: self.rest.clone(),
            interaction: self.interaction.clone(),
            state: self.state.clone(),
        }
    }

    pub fn raw(&self) -> &Interaction {
        &self.interaction
    }

    pub fn state(&self) -> ReplyState {
        ReplyState::from_byte(self.state.load(std::sync::atomic::Ordering::Acquire))
    }

    pub async fn reply(&mut self, message: &MessageBody, ephemeral: bool) -> Result<()> {
        self.require_fresh()?;
        let message = ephemeral_body(message, ephemeral);
        self.rest.respond(&self.interaction, &message).await?;
        self.set_state(ReplyState::Replied);
        Ok(())
    }

    pub async fn defer_reply(&mut self, ephemeral: bool) -> Result<()> {
        self.require_fresh()?;
        self.rest.defer(&self.interaction, ephemeral).await?;
        self.set_state(ReplyState::Deferred);
        Ok(())
    }

    pub async fn update(&mut self, message: &MessageBody) -> Result<()> {
        self.require_fresh()?;
        self.rest
            .update_component_message(&self.interaction, message)
            .await?;
        self.set_state(ReplyState::Replied);
        Ok(())
    }

    pub async fn defer_update(&mut self) -> Result<()> {
        self.require_fresh()?;
        self.rest.defer_update(&self.interaction).await?;
        self.set_state(ReplyState::Deferred);
        Ok(())
    }

    pub async fn autocomplete(&mut self, choices: &[CommandChoice]) -> Result<()> {
        self.require_fresh()?;
        self.rest.autocomplete(&self.interaction, choices).await?;
        self.set_state(ReplyState::Acknowledged);
        Ok(())
    }

    pub async fn show_modal(&mut self, modal: &Modal) -> Result<()> {
        self.require_fresh()?;
        self.rest.show_modal(&self.interaction, modal).await?;
        self.set_state(ReplyState::Acknowledged);
        Ok(())
    }

    pub async fn fetch_reply(&self) -> Result<Message> {
        self.require_message_callback()?;
        self.rest.get_interaction_response(&self.interaction).await
    }

    pub async fn edit_reply(
        &mut self,
        message: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        self.require_message_callback()?;
        let edited = self
            .rest
            .edit_interaction_response_with_files(&self.interaction, message, files)
            .await?;
        self.set_state(ReplyState::Replied);
        Ok(edited)
    }

    pub async fn delete_reply(&self) -> Result<()> {
        self.require_message_callback()?;
        self.rest
            .delete_interaction_response(&self.interaction)
            .await
    }

    pub async fn follow_up(
        &self,
        message: &MessageBody,
        files: &[MessageFile],
        ephemeral: bool,
    ) -> Result<Message> {
        self.require_message_callback()?;
        let message = ephemeral_body(message, ephemeral);
        self.rest
            .follow_up_with_files(&self.interaction, &message, files)
            .await
    }

    fn require_fresh(&self) -> Result<()> {
        if self.state() != ReplyState::Fresh {
            return Err(Error::InteractionAlreadyAcknowledged);
        }
        Ok(())
    }

    fn require_message_callback(&self) -> Result<()> {
        if !matches!(self.state(), ReplyState::Deferred | ReplyState::Replied) {
            return Err(Error::InteractionUnanswered);
        }
        Ok(())
    }

    fn set_state(&self, state: ReplyState) {
        self.state
            .store(state as u8, std::sync::atomic::Ordering::Release);
    }
}

fn ephemeral_body(message: &MessageBody, ephemeral: bool) -> std::borrow::Cow<'_, MessageBody> {
    if ephemeral {
        let mut message = message.clone();
        message.flags = Some(message.flags.unwrap_or_default() | MessageFlags::EPHEMERAL.bits());
        std::borrow::Cow::Owned(message)
    } else {
        std::borrow::Cow::Borrowed(message)
    }
}
