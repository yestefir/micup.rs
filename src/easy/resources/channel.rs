use super::{ChannelResource, GuildResource, MessageResource};
use crate::{
    Result,
    model::{MessageBody, Patch},
    rest::{ChannelEdit, Invite, InviteCreate, MessageCursor, MessageFile},
};

impl ChannelResource {
    pub fn guild(&self) -> Option<GuildResource> {
        self.resources.guild(self.guild_id.as_deref()?)
    }

    pub async fn fetch(&self) -> Result<Self> {
        self.resources.fetch_channel(&self.id).await
    }

    pub async fn send(&self, body: &MessageBody) -> Result<MessageResource> {
        self.send_with_files(body, &[]).await
    }

    pub async fn send_with_files(
        &self,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<MessageResource> {
        self.rest()
            .send_message_with_files(&self.id, body, files)
            .await
            .map(|message| self.resources.bind(message))
    }

    pub async fn send_typing(&self) -> Result<()> {
        self.rest().trigger_typing(&self.id).await
    }

    pub async fn fetch_message(&self, message: &str) -> Result<MessageResource> {
        self.resources.fetch_message(&self.id, message).await
    }

    pub async fn fetch_messages(
        &self,
        cursor: Option<MessageCursor<'_>>,
        limit: Option<u8>,
    ) -> Result<Vec<MessageResource>> {
        let messages = self.rest().list_messages(&self.id, cursor, limit).await?;
        Ok(messages
            .into_iter()
            .map(|message| self.resources.bind(message))
            .collect())
    }

    pub async fn bulk_delete(&self, messages: &[&str], reason: Option<&str>) -> Result<()> {
        self.rest()
            .bulk_delete_messages(&self.id, messages, reason)
            .await
    }

    pub async fn create_invite(
        &self,
        invite: &InviteCreate,
        reason: Option<&str>,
    ) -> Result<Invite> {
        self.rest().create_invite(&self.id, invite, reason).await
    }

    pub async fn edit(&self, edit: &ChannelEdit, reason: Option<&str>) -> Result<Self> {
        self.rest()
            .edit_channel(&self.id, edit, reason)
            .await
            .map(|channel| self.resources.bind(channel))
    }

    pub async fn set_topic(&self, topic: Option<&str>, reason: Option<&str>) -> Result<Self> {
        let topic = topic.map_or(Patch::Clear, |topic| Patch::Set(topic.to_owned()));
        self.edit(
            &ChannelEdit {
                topic,
                ..ChannelEdit::default()
            },
            reason,
        )
        .await
    }

    pub async fn delete(&self, reason: Option<&str>) -> Result<()> {
        self.rest().delete_channel(&self.id, reason).await
    }
}
