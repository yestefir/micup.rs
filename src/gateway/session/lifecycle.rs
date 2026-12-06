use super::Session;
use crate::{ClientLog, Error, Result, gateway::GatewayError};
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::sync::broadcast;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewayLifecycle {
    Ready {
        resumed: bool,
    },
    Disconnected {
        close_code: Option<u16>,
        retry_in: Option<Duration>,
    },
    SessionReset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReconnectPolicy {
    pub initial: Duration,
    pub maximum: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            initial: Duration::from_secs(1),
            maximum: Duration::from_secs(15),
        }
    }
}

impl ReconnectPolicy {
    pub(super) fn validate(self) -> Result<()> {
        if self.initial < Duration::from_millis(1)
            || self.maximum < self.initial
            || self.maximum > Duration::from_millis(i32::MAX as u64)
        {
            return Err(Error::Configuration("invalid Micup reconnect delay range"));
        }
        Ok(())
    }
}

impl Session {
    pub fn lifecycle_events(&self) -> broadcast::Receiver<GatewayLifecycle> {
        self.lifecycle.subscribe()
    }

    /// Subscribes to server error packets, including voice and command refusals.
    pub fn gateway_errors(&self) -> broadcast::Receiver<GatewayError> {
        self.gateway_errors.subscribe()
    }

    pub(super) fn publish_gateway_error(&self, data: Value) {
        let _ = self.gateway_errors.send(GatewayError {
            shard_id: self.shard().id,
            data: Arc::new(data),
        });
    }

    pub(super) fn publish_lifecycle(&self, lifecycle: GatewayLifecycle) {
        let _ = self.lifecycle.send(lifecycle);
        if let Some(logger) = &self.options.logger {
            logger.emit(ClientLog::Gateway {
                shard_id: self.shard().id,
                lifecycle,
            });
        }
    }
}
