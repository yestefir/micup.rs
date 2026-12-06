use super::Client;
use crate::{
    ClientLog, Error, Event, Result,
    events::{INTERACTION_CREATE, guarded_task},
    model::{Interaction, locale::MessageCatalog},
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

const DEFAULT_ERROR_REPLY: &str = "Something went wrong while running this command.";

pub type ErrorReplyHandler = dyn Fn(&Error, &Interaction) -> Option<String> + Send + Sync;

#[derive(Clone, Default)]
pub enum ErrorReply {
    #[default]
    Default,
    Disabled,
    Text(String),
    Handler(Arc<ErrorReplyHandler>),
}

impl std::fmt::Debug for ErrorReply {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Default => formatter.write_str("Default"),
            Self::Disabled => formatter.write_str("Disabled"),
            Self::Text(text) => formatter.debug_tuple("Text").field(text).finish(),
            Self::Handler(_) => formatter.write_str("Handler(..)"),
        }
    }
}

impl ErrorReply {
    pub fn handler(
        callback: impl Fn(&Error, &Interaction) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self::Handler(Arc::new(callback))
    }

    pub(super) fn content(
        &self,
        error: &Error,
        interaction: &Interaction,
        catalog: Option<&MessageCatalog>,
    ) -> Option<String> {
        let default = || {
            catalog
                .filter(|catalog| catalog.contains("error.generic"))
                .map(|catalog| catalog.text(interaction, "error.generic").to_owned())
                .unwrap_or_else(|| DEFAULT_ERROR_REPLY.to_owned())
        };
        match self {
            Self::Default => Some(default()),
            Self::Disabled => None,
            Self::Text(text) => (!text.is_empty()).then(|| text.clone()),
            Self::Handler(handler) => {
                catch_unwind(AssertUnwindSafe(|| handler(error, interaction)))
                    .unwrap_or_else(|_| Some(default()))
                    .filter(|text| !text.is_empty())
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HandlerErrors {
    /// Returns handler failures so the Gateway can reconnect and replay.
    #[default]
    Replay,
    /// Reports failures and continues running other handlers.
    Report,
}

pub(super) type HandlerErrorCallback = Box<dyn Fn(&Error, &Event) + Send + Sync>;

impl Client {
    pub fn on_handler_error(&mut self, callback: impl Fn(&Error, &Event) + Send + Sync + 'static) {
        self.on_handler_error = Some(Box::new(callback));
    }

    pub async fn handle_dispatch(&self, event: Event) -> Result<()> {
        self.publish_interaction(&event);
        self.dispatch_handlers(event).await
    }

    pub(super) fn publish_interaction(&self, event: &Event) {
        if self.interactions.receiver_count() != 0
            && let Ok(Some(interaction)) = INTERACTION_CREATE.decode(event)
        {
            let _ = self.interactions.send(Arc::new(interaction));
        }
    }

    pub(super) async fn dispatch_handlers(&self, event: Event) -> Result<()> {
        let event = Arc::new(event);
        self.events
            .dispatch(event.clone(), |error, event| {
                self.handler_failed(error, event)
            })
            .await?;
        match INTERACTION_CREATE.decode(&event) {
            Ok(Some(interaction)) => {
                if let Err(error) = guarded_task(
                    async { self.routes.handle(interaction).await.map(|_| ()) },
                    None,
                )
                .await
                {
                    self.handler_failed(error, &event)?;
                }
            }
            Ok(None) => {}
            Err(error) => self.handler_failed(error, &event)?,
        }
        Ok(())
    }

    fn handler_failed(&self, error: Error, event: &Event) -> Result<()> {
        if let Some(logger) = self.rest().logger() {
            logger.emit(ClientLog::HandlerFailed {
                shard_id: event.shard_id,
                event: event.name.clone(),
                sequence: event.sequence,
            });
        }
        if let Some(callback) = &self.on_handler_error {
            let _ = std::panic::catch_unwind(AssertUnwindSafe(|| callback(&error, event)));
        }
        match self.handler_errors {
            HandlerErrors::Replay => Err(error),
            HandlerErrors::Report => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn error_replies_support_defaults_overrides_and_localized_fallbacks() {
        let interaction: Interaction = serde_json::from_value(json!({
            "id":"1", "application_id":"2", "token":"token", "type":2, "locale":"tr"
        }))
        .unwrap();
        let catalog = MessageCatalog::new(
            "en-US",
            BTreeMap::from([(
                "en-US".into(),
                BTreeMap::from([("error.generic".into(), "Localized".into())]),
            )]),
        )
        .unwrap();
        let error = Error::Gateway("failure");

        assert_eq!(
            ErrorReply::default().content(&error, &interaction, Some(&catalog)),
            Some("Localized".into())
        );
        assert_eq!(
            ErrorReply::Text("Custom".into()).content(&error, &interaction, None),
            Some("Custom".into())
        );
        assert_eq!(
            ErrorReply::Disabled.content(&error, &interaction, None),
            None
        );
        assert_eq!(
            ErrorReply::handler(|_, _| Some("Dynamic".into())).content(&error, &interaction, None),
            Some("Dynamic".into())
        );
        assert_eq!(
            ErrorReply::handler(|_, _| panic!("reply handler failed")).content(
                &error,
                &interaction,
                Some(&catalog)
            ),
            Some("Localized".into())
        );
    }
}
