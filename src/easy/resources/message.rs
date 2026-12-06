use super::{
    ChannelResource, GuildResource, MessageResource, MessageUpdateResource, ReactionResource,
    UserResource,
};
use crate::{
    Result,
    model::{MessageBody, MessageReference},
    rest::MessageFile,
};

impl MessageResource {
    pub fn author(&self) -> UserResource {
        self.resources.bind(self.raw.author.clone())
    }

    pub fn channel(&self) -> Option<ChannelResource> {
        self.resources.channel(&self.channel_id)
    }

    pub fn guild(&self) -> Option<GuildResource> {
        self.resources.guild(self.guild_id.as_deref()?)
    }

    pub async fn fetch(&self) -> Result<Self> {
        self.resources
            .fetch_message(&self.channel_id, &self.id)
            .await
    }

    pub async fn reply(&self, body: MessageBody) -> Result<Self> {
        self.reply_with_files(body, &[]).await
    }

    pub async fn reply_with_files(
        &self,
        mut body: MessageBody,
        files: &[MessageFile],
    ) -> Result<Self> {
        body.message_reference = Some(MessageReference {
            message_id: self.id.clone(),
            channel_id: self.channel_id.clone(),
        });
        self.rest()
            .send_message_with_files(&self.channel_id, &body, files)
            .await
            .map(|raw| self.resources.bind(raw))
    }

    pub async fn edit(&self, body: &MessageBody) -> Result<Self> {
        self.edit_with_files(body, &[]).await
    }

    pub async fn edit_with_files(&self, body: &MessageBody, files: &[MessageFile]) -> Result<Self> {
        self.rest()
            .edit_message_with_files(&self.channel_id, &self.id, body, files)
            .await
            .map(|raw| self.resources.bind(raw))
    }

    pub async fn delete(&self, reason: Option<&str>) -> Result<()> {
        self.rest()
            .delete_message_with_reason(&self.channel_id, &self.id, reason)
            .await
    }

    pub async fn react(&self, emoji: &str) -> Result<()> {
        self.rest()
            .add_reaction(&self.channel_id, &self.id, emoji)
            .await
    }

    pub async fn unreact(&self, emoji: &str) -> Result<()> {
        self.rest()
            .remove_reaction(&self.channel_id, &self.id, emoji)
            .await
    }

    pub async fn remove_all_reactions(&self) -> Result<()> {
        self.rest()
            .delete_reactions(&self.channel_id, &self.id, None, None)
            .await
    }

    pub async fn pin(&self, reason: Option<&str>) -> Result<()> {
        self.rest()
            .pin_message(&self.channel_id, &self.id, reason)
            .await
    }

    pub async fn unpin(&self, reason: Option<&str>) -> Result<()> {
        self.rest()
            .unpin_message(&self.channel_id, &self.id, reason)
            .await
    }

    pub async fn crosspost(&self) -> Result<Self> {
        self.rest()
            .crosspost_message(&self.channel_id, &self.id)
            .await
            .map(|raw| self.resources.bind(raw))
    }

    pub async fn suppress_embeds(&self, suppress: bool) -> Result<Self> {
        self.rest()
            .suppress_embeds(&self.channel_id, &self.id, suppress)
            .await
            .map(|raw| self.resources.bind(raw))
    }
}

impl MessageUpdateResource {
    pub async fn fetch(&self) -> Result<MessageResource> {
        self.resources
            .fetch_message(&self.channel_id, &self.id)
            .await
    }
}

impl ReactionResource {
    pub async fn fetch_message(&self) -> Result<MessageResource> {
        self.resources
            .fetch_message(&self.target.channel_id, &self.target.message_id)
            .await
    }

    pub async fn fetch_user(&self) -> Result<UserResource> {
        self.resources.fetch_user(&self.reaction.user_id).await
    }
}
