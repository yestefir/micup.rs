mod listing;
mod pins;
mod reactions;
mod search;

pub use listing::MessageCursor;
pub use pins::{Pin, PinsPage};
pub use reactions::ReactionUsersPage;
pub use search::{AuthorType, MessageSearch, MessageSearchResult, MessageSort, SortOrder};

use super::{MessageFile, Method, RequestOptions, RestClient, attachments::MessagePayload, id};
use crate::{
    Error, Result,
    model::{Channel, Message, MessageBody, MessageFlags, limits, message_reference_type},
};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize)]
pub struct MessageForward {
    pub channel_id: String,
    pub message_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachment_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embed_indices: Option<Vec<u32>>,
}

impl RestClient {
    pub async fn send_message(&self, channel_id: &str, body: &MessageBody) -> Result<Message> {
        self.send_message_with_files(channel_id, body, &[]).await
    }

    pub async fn send_message_with_files(
        &self,
        channel_id: &str,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        let payload = MessagePayload::new(body, files)?;
        self.request_payload(
            Method::POST,
            &["channels", id(channel_id)?, "messages"],
            RequestOptions {
                idempotent: body.enforce_nonce && body.nonce.is_some(),
                ..RequestOptions::default()
            },
            |request| payload.apply(request),
        )
        .await
    }

    pub async fn get_message(&self, channel_id: &str, message_id: &str) -> Result<Message> {
        self.request(
            Method::GET,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            &[],
            None,
        )
        .await
    }

    pub async fn edit_message(
        &self,
        channel_id: &str,
        message_id: &str,
        body: &MessageBody,
    ) -> Result<Message> {
        self.edit_message_with_files(channel_id, message_id, body, &[])
            .await
    }

    pub async fn edit_message_with_files(
        &self,
        channel_id: &str,
        message_id: &str,
        body: &MessageBody,
        files: &[MessageFile],
    ) -> Result<Message> {
        let payload = MessagePayload::new(body, files)?;
        self.request_payload(
            Method::PATCH,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            RequestOptions::default(),
            |request| payload.apply(request),
        )
        .await
    }

    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<()> {
        self.delete_message_with_reason(channel_id, message_id, None)
            .await
    }

    pub async fn delete_message_with_reason(
        &self,
        channel_id: &str,
        message_id: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            None,
            reason,
        )
        .await
    }

    pub async fn crosspost_message(&self, channel: &str, message: &str) -> Result<Message> {
        self.request(
            Method::POST,
            &[
                "channels",
                id(channel)?,
                "messages",
                id(message)?,
                "crosspost",
            ],
            &[],
            None,
        )
        .await
    }

    pub async fn forward_message(
        &self,
        channel: &str,
        forward: &MessageForward,
    ) -> Result<Message> {
        id(&forward.channel_id)?;
        id(&forward.message_id)?;
        if let Some(guild) = &forward.guild_id {
            id(guild)?;
        }
        if forward
            .attachment_ids
            .as_ref()
            .is_some_and(|ids| ids.len() > limits::ATTACHMENTS)
            || forward
                .embed_indices
                .as_ref()
                .is_some_and(|indices| indices.len() > limits::EMBEDS)
        {
            return Err(Error::Configuration(
                "too many Micup forward attachments or embeds",
            ));
        }
        for attachment in forward.attachment_ids.iter().flatten() {
            id(attachment)?;
        }
        let mut reference = serde_json::to_value(forward)?;
        reference["type"] = json!(message_reference_type::FORWARD);
        self.request(
            Method::POST,
            &["channels", id(channel)?, "messages"],
            &[],
            Some(&json!({"message_reference":reference})),
        )
        .await
    }

    pub async fn trigger_typing(&self, channel: &str) -> Result<()> {
        self.request::<Value>(
            Method::POST,
            &["channels", id(channel)?, "typing"],
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn create_dm(&self, user: &str) -> Result<Channel> {
        self.request(
            Method::POST,
            &["users", "@me", "channels"],
            &[],
            Some(&json!({"recipient_id":id(user)?})),
        )
        .await
    }

    pub async fn send_dm(&self, user: &str, body: &MessageBody) -> Result<Message> {
        let channel = self.create_dm(user).await?;
        self.send_message(&channel.id, body).await
    }

    pub async fn bulk_delete_messages(
        &self,
        channel: &str,
        messages: &[&str],
        reason: Option<&str>,
    ) -> Result<()> {
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for &message in messages {
            if seen.insert(id(message)?) {
                ids.push(message);
            }
            if ids.len() > limits::BULK_DELETE {
                break;
            }
        }
        if !(1..=limits::BULK_DELETE).contains(&ids.len()) {
            return Err(Error::Configuration(
                "provide 1 to 100 unique Micup message IDs",
            ));
        }
        self.request_with::<Value>(
            Method::POST,
            &["channels", id(channel)?, "messages", "bulk-delete"],
            Some(&json!({"message_ids":ids})),
            RequestOptions {
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
        .map(|_| ())
    }

    pub async fn delete_attachment(
        &self,
        channel: &str,
        message: &str,
        attachment: &str,
    ) -> Result<()> {
        self.request::<Value>(
            Method::DELETE,
            &[
                "channels",
                id(channel)?,
                "messages",
                id(message)?,
                "attachments",
                id(attachment)?,
            ],
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn suppress_embeds(
        &self,
        channel: &str,
        message: &str,
        suppress: bool,
    ) -> Result<Message> {
        const EDITABLE_FLAGS: MessageFlags = MessageFlags::SUPPRESS_EMBEDS
            .union(MessageFlags::SUPPRESS_NOTIFICATIONS)
            .union(MessageFlags::VOICE_MESSAGE);
        let current = self.get_message(channel, message).await?;
        let mut flags = MessageFlags::from_bits_retain(current.flags) & EDITABLE_FLAGS;
        flags.set(MessageFlags::SUPPRESS_EMBEDS, suppress);
        self.edit_message(
            channel,
            message,
            &MessageBody {
                flags: Some(flags.bits()),
                ..MessageBody::default()
            },
        )
        .await
    }
}
