use super::webhook_path;
use crate::{
    Error, Result,
    model::{Message, MessageBody},
    rest::{
        MessageFile, Method, RequestOptions, RestClient, attachments::MessagePayload,
        guilds::name_length, id, query_pairs,
    },
};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default)]
pub struct WebhookExecuteOptions<'a> {
    pub wait: bool,
    pub thread_id: Option<&'a str>,
    pub thread_name: Option<&'a str>,
    pub applied_tags: Option<&'a [&'a str]>,
    pub username: Option<&'a str>,
    pub avatar_url: Option<&'a str>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct WebhookMessageEdit {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flags: Option<u64>,
}

impl RestClient {
    pub async fn execute_webhook(
        &self,
        webhook: &str,
        token: &str,
        message: &MessageBody,
        files: &[MessageFile],
        options: WebhookExecuteOptions<'_>,
    ) -> Result<Option<Message>> {
        if message
            .components
            .as_ref()
            .is_some_and(|components| !components.is_empty())
        {
            return Err(Error::Configuration(
                "Micup incoming webhook messages cannot carry components",
            ));
        }
        if message.content.as_deref().is_none_or(str::is_empty)
            && message.embeds.as_ref().is_none_or(Vec::is_empty)
            && message.uploads.is_empty()
            && files.is_empty()
            && message.sticker_ids.is_empty()
            && message.favorite_meme_id.is_none()
        {
            return Err(Error::Configuration(
                "Micup webhook messages need content or an attachment",
            ));
        }
        if options
            .thread_name
            .is_some_and(|name| !name_length(name, 100) || options.thread_id.is_some())
        {
            return Err(Error::Configuration(
                "choose an existing Micup thread or a new forum post name",
            ));
        }
        let mut payload = MessagePayload::new(message, files)?;
        for (field, value) in [
            ("thread_name", options.thread_name),
            ("username", options.username),
            ("avatar_url", options.avatar_url),
        ] {
            if let Some(value) = value {
                payload.json[field] = json!(value);
            }
        }
        if let Some(tags) = options.applied_tags {
            if tags.len() > 5 || (!tags.is_empty() && options.thread_name.is_none()) {
                return Err(Error::Configuration(
                    "Micup webhook forum posts accept up to five tags",
                ));
            }
            for tag in tags {
                id(tag)?;
            }
            payload.json["applied_tags"] = json!(tags);
        }
        let path = webhook_path(webhook, Some(token))?;
        let query = query_pairs([
            ("thread_id", options.thread_id.map(id).transpose()?),
            ("wait", options.wait.then_some("true")),
        ]);
        let request = RequestOptions {
            query: &query,
            anonymous: true,
            idempotent: message.enforce_nonce && message.nonce.is_some(),
            ..RequestOptions::default()
        };
        if options.wait {
            self.request_payload(Method::POST, &path, request, |builder| {
                payload.apply(builder)
            })
            .await
            .map(Some)
        } else {
            self.request_payload::<Value>(Method::POST, &path, request, |builder| {
                payload.apply(builder)
            })
            .await
            .map(|_| None)
        }
    }

    pub async fn get_webhook_message(
        &self,
        webhook: &str,
        token: &str,
        message: &str,
        thread: Option<&str>,
    ) -> Result<Message> {
        self.webhook_message(Method::GET, webhook, token, message, thread, None)
            .await
    }

    pub async fn edit_webhook_message(
        &self,
        webhook: &str,
        token: &str,
        message: &str,
        thread: Option<&str>,
        edit: &WebhookMessageEdit,
    ) -> Result<Message> {
        if edit.content.is_none() && edit.embeds.is_none() && edit.flags.is_none() {
            return Err(Error::Configuration(
                "Micup webhook message edit has no changes",
            ));
        }
        self.webhook_message(
            Method::PATCH,
            webhook,
            token,
            message,
            thread,
            Some(&json!(edit)),
        )
        .await
    }

    pub async fn delete_webhook_message(
        &self,
        webhook: &str,
        token: &str,
        message: &str,
        thread: Option<&str>,
    ) -> Result<()> {
        self.webhook_message::<Value>(Method::DELETE, webhook, token, message, thread, None)
            .await
            .map(|_| ())
    }

    async fn webhook_message<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        webhook: &str,
        token: &str,
        message: &str,
        thread: Option<&str>,
        body: Option<&Value>,
    ) -> Result<T> {
        let mut path = webhook_path(webhook, Some(token))?;
        path.extend(["messages", id(message)?]);
        let query = query_pairs([("thread_id", thread.map(id).transpose()?)]);
        self.request_with(
            method,
            &path,
            body,
            RequestOptions {
                query: &query,
                anonymous: true,
                ..RequestOptions::default()
            },
        )
        .await
    }
}
