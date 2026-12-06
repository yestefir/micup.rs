use super::Client;
use crate::{Error, Result, interaction::InteractionContext, model::Interaction};
use std::{future::Future, sync::Arc, time::Duration};
use tokio::{
    sync::broadcast::{self, error::RecvError},
    time::timeout,
};

pub(super) struct InteractionReceiver {
    pub interactions: broadcast::Receiver<Arc<Interaction>>,
    pub shutdown: broadcast::Receiver<()>,
}

impl InteractionReceiver {
    pub async fn matching(
        &mut self,
        mut filter: impl FnMut(&Interaction) -> bool,
        wait: Option<Duration>,
    ) -> Result<Arc<Interaction>> {
        let receive = async {
            loop {
                tokio::select! {
                    biased;
                    _ = self.shutdown.recv() => return Err(Error::GatewayDisconnected),
                    event = self.interactions.recv() => match event {
                        Ok(event) if filter(&event) => return Ok(event),
                        Ok(_) => {},
                        Err(RecvError::Closed) => return Err(Error::GatewayDisconnected),
                        Err(RecvError::Lagged(count)) => return Err(Error::InteractionWaitLagged(count)),
                    }
                }
            }
        };
        match wait {
            Some(wait) => timeout(wait, receive)
                .await
                .map_err(|_| Error::InteractionWaitTimedOut)?,
            None => receive.await,
        }
    }
}

impl Client {
    /// Subscribes immediately. Dropping the returned future removes the listener.
    pub fn await_interaction<F>(
        &self,
        filter: F,
        wait: Option<Duration>,
    ) -> impl Future<Output = Result<InteractionContext>> + '_
    where
        F: FnMut(&Interaction) -> bool + Send + 'static,
    {
        let mut receiver = InteractionReceiver {
            interactions: self.interactions.subscribe(),
            shutdown: self.shutdown.subscribe(),
        };
        async move {
            let event = receiver.matching(filter, wait).await?;
            Ok(self.interaction((*event).clone()))
        }
    }
}
