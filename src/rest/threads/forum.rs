use super::{validate_applied_tags, validate_start};
use crate::{
    Error, Result,
    model::{Channel, ForumTag, Member, Message, MessageBody, limits},
    rest::{
        MessageFile, Method, RequestOptions, RestClient, attachments::MessagePayload,
        channels::validate_forum_emoji, guilds::name_length, id,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Serialize)]
pub struct ForumPostInput {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_archive_duration: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_user: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applied_tags: Option<Vec<String>>,
    pub message: MessageBody,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ForumPost {
    #[serde(flatten)]
    pub channel: Channel,
    pub message: Option<Message>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ForumPostData {
    pub owner: Option<Member>,
    pub first_message: Option<Message>,
}

impl RestClient {
    pub async fn create_forum_post(
        &self,
        channel: &str,
        post: &ForumPostInput,
        files: &[MessageFile],
        reason: Option<&str>,
    ) -> Result<ForumPost> {
        validate_start(
            &post.name,
            post.auto_archive_duration,
            post.rate_limit_per_user,
        )?;
        if let Some(tags) = &post.applied_tags {
            validate_applied_tags(tags)?;
        }
        let message = &post.message;
        if message.message_reference.is_some()
            || message.tts.is_some()
            || message.nonce.is_some()
            || message.enforce_nonce
        {
            return Err(Error::Configuration(
                "Micup forum starter messages do not accept replies, text-to-speech or nonces",
            ));
        }
        if message
            .content
            .as_ref()
            .is_none_or(|content| content.trim().is_empty())
            && message.embeds.as_ref().is_none_or(Vec::is_empty)
            && message.attachments.as_ref().is_none_or(Vec::is_empty)
            && message.uploads.is_empty()
            && files.is_empty()
            && message.sticker_ids.is_empty()
            && message.favorite_meme_id.is_none()
        {
            return Err(Error::Configuration(
                "Micup forum posts need a starter message",
            ));
        }
        let mut payload = MessagePayload::new(message, files)?;
        let mut body = serde_json::to_value(post)?;
        body["message"] = payload.json;
        payload.json = body;
        self.request_payload(
            Method::POST,
            &["channels", id(channel)?, "threads"],
            RequestOptions {
                audit_reason: reason,
                ..RequestOptions::default()
            },
            |request| payload.apply(request),
        )
        .await
    }

    pub async fn forum_post_data(
        &self,
        channel: &str,
        threads: &[&str],
    ) -> Result<BTreeMap<String, ForumPostData>> {
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for &thread in threads {
            if seen.insert(id(thread)?) {
                ids.push(thread);
            }
            if ids.len() > limits::FORUM_POST_DATA_THREADS {
                break;
            }
        }
        if !(1..=limits::FORUM_POST_DATA_THREADS).contains(&ids.len()) {
            return Err(Error::Configuration(
                "provide 1 to 100 unique Micup forum threads",
            ));
        }
        #[derive(Deserialize)]
        struct PostData {
            threads: BTreeMap<String, ForumPostData>,
        }
        let response: PostData = self
            .request_with(
                Method::POST,
                &["channels", id(channel)?, "post-data"],
                Some(&json!({"thread_ids":ids})),
                RequestOptions {
                    idempotent: true,
                    ..RequestOptions::default()
                },
            )
            .await?;
        Ok(response.threads)
    }

    pub async fn create_forum_tag(
        &self,
        channel: &str,
        tag: &ForumTag,
        reason: Option<&str>,
    ) -> Result<Channel> {
        let body = validate_tag(tag)?;
        self.audited(
            Method::POST,
            &["channels", id(channel)?, "tags"],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn edit_forum_tag(
        &self,
        channel: &str,
        tag: &str,
        edit: &ForumTag,
        reason: Option<&str>,
    ) -> Result<Channel> {
        let body = validate_tag(edit)?;
        self.audited(
            Method::PUT,
            &["channels", id(channel)?, "tags", id(tag)?],
            Some(&body),
            reason,
        )
        .await
    }

    pub async fn delete_forum_tag(
        &self,
        channel: &str,
        tag: &str,
        reason: Option<&str>,
    ) -> Result<Channel> {
        self.audited(
            Method::DELETE,
            &["channels", id(channel)?, "tags", id(tag)?],
            None,
            reason,
        )
        .await
    }
}

fn validate_tag(tag: &ForumTag) -> Result<serde_json::Value> {
    if !name_length(&tag.name, limits::FORUM_TAG_NAME) {
        return Err(Error::Configuration("invalid Micup forum tag name"));
    }
    validate_forum_emoji(&tag.emoji)?;
    Ok(
        json!({"name":tag.name, "moderated":tag.moderated, "emoji_id":tag.emoji.emoji_id, "emoji_name":tag.emoji.emoji_name}),
    )
}
