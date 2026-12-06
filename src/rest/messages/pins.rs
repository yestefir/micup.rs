use super::{Method, RequestOptions, RestClient, id};
use crate::rest::pagination::{page_limit, page_stream};
use crate::{
    Result,
    model::{Message, limits::PINS_PER_PAGE},
};
use futures_util::Stream;
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize)]
pub struct Pin {
    pub message: Message,
    pub pinned_at: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PinsPage {
    pub items: Vec<Pin>,
    pub has_more: bool,
}

impl RestClient {
    pub async fn pin_message(
        &self,
        channel: &str,
        message: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.change_pin(Method::PUT, channel, message, reason).await
    }

    pub async fn unpin_message(
        &self,
        channel: &str,
        message: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.change_pin(Method::DELETE, channel, message, reason)
            .await
    }

    async fn change_pin(
        &self,
        method: Method,
        channel: &str,
        message: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.request_with::<Value>(
            method,
            &["channels", id(channel)?, "pins", id(message)?],
            None,
            RequestOptions {
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
        .map(|_| ())
    }

    pub async fn list_pins(
        &self,
        channel: &str,
        before: Option<&str>,
        limit: Option<u8>,
    ) -> Result<PinsPage> {
        let limit = page_limit(limit, PINS_PER_PAGE)?;
        let query: Vec<_> = [("before", before), ("limit", limit.as_deref())]
            .into_iter()
            .filter_map(|(name, value)| value.map(|value| (name, value)))
            .collect();
        self.request(
            Method::GET,
            &["channels", id(channel)?, "messages", "pins"],
            &query,
            None,
        )
        .await
    }

    pub fn iterate_pins<'a>(&'a self, channel: &'a str) -> impl Stream<Item = Result<Pin>> + 'a {
        page_stream(None, move |before| async move {
            let page = self
                .list_pins(channel, before.as_deref(), Some(PINS_PER_PAGE))
                .await?;
            let next = if page.has_more {
                page.items
                    .last()
                    .filter(|pin| Some(pin.pinned_at.as_str()) != before.as_deref())
                    .map(|pin| pin.pinned_at.clone())
            } else {
                None
            };
            Ok((page.items, next))
        })
    }
}
