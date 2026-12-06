use super::Client;
use crate::{
    ClientLog, Error, Event, Result,
    events::{INTERACTION_CREATE, guarded_task},
};
use std::{panic::AssertUnwindSafe, sync::Arc};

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
