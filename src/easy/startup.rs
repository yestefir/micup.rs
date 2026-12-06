use super::Client;
use crate::{Error, Result, Session};
use std::time::Duration;
use tokio::time::timeout;

impl Client {
    /// Waits until all configured shards are ready, or returns on shutdown or timeout.
    pub async fn wait_until_ready(&self, limit: Duration) -> Result<()> {
        let mut shutdown = self.shutdown.subscribe();
        let ready = async {
            while !self.is_ready() {
                futures_util::future::join_all(self.sessions().iter().map(Session::wait_ready))
                    .await;
            }
        };
        tokio::select! {
            biased;
            _ = shutdown.recv() => Err(Error::GatewayDisconnected),
            result = timeout(limit, ready) => result.map_err(|_| Error::GatewayReadyTimedOut),
        }
    }

    pub(super) async fn register_startup_commands(&self) -> Result<()> {
        if let Some(scope) = &self.register_on_start
            && !self.command_definitions().is_empty()
        {
            self.wait_until_ready(Duration::from_secs(15)).await?;
            self.register_commands(scope).await?;
        }
        Ok(())
    }
}
