use super::{DispatchObserver, GatewayLifecycle, Progress, Session};
use crate::{
    Error, Result,
    gateway::{
        Event, OP_DISPATCH, OP_GATEWAY_ERROR, OP_HEARTBEAT, OP_HEARTBEAT_ACK, OP_HELLO,
        OP_INVALID_SESSION, OP_RECONNECT, OP_RESUME,
        commands::CommandLimits,
        socket::{Socket, receive, receive_hello, send},
    },
};
use serde_json::json;
use std::{future::Future, sync::Mutex, time::Duration};
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at, timeout};

pub(super) struct Connection<'a> {
    pub(super) socket: Socket,
    pub(super) heartbeat: Interval,
    pub(super) command_limits: CommandLimits,
    pending_heartbeat: Option<Instant>,
    latency: &'a Mutex<Option<Duration>>,
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        *self
            .latency
            .lock()
            .expect("heartbeat latency lock poisoned") = None;
    }
}

impl Connection<'_> {
    pub(super) async fn tick(&mut self, sequence: Option<u64>) -> Result<()> {
        if self.pending_heartbeat.is_some() {
            return Err(Error::Gateway(
                "Micup Gateway heartbeat was not acknowledged",
            ));
        }
        self.beat(sequence).await
    }

    async fn beat(&mut self, sequence: Option<u64>) -> Result<()> {
        self.pending_heartbeat.get_or_insert_with(Instant::now);
        send(&mut self.socket, OP_HEARTBEAT, json!(sequence)).await
    }

    pub(super) async fn control(&mut self, opcode: u8, sequence: Option<u64>) -> Result<()> {
        match opcode {
            OP_HEARTBEAT_ACK => {
                if let Some(sent) = self.pending_heartbeat.take() {
                    *self
                        .latency
                        .lock()
                        .expect("heartbeat latency lock poisoned") = Some(sent.elapsed());
                }
                Ok(())
            }
            OP_HEARTBEAT => self.beat(sequence).await,
            OP_RECONNECT => Err(Error::GatewayReconnectRequested),
            OP_HELLO => Err(Error::Gateway("duplicate Micup Gateway HELLO")),
            _ => Ok(()),
        }
    }
}

impl Session {
    pub(super) async fn run_connection<H, F>(
        &self,
        progress: &mut Progress,
        handle: &mut H,
        observer: Option<DispatchObserver<'_>>,
    ) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        let resume = progress.resume();
        let mut presence = self.presence.subscribe();
        let identify_slot = match resume {
            Some(_) => None,
            None => Some(self.wait_for_identify().await?),
        };
        let mut socket = Socket::open(&self.endpoint, self.options.compress).await?;
        let heartbeat_ms = timeout(Duration::from_secs(10), receive_hello(&mut socket))
            .await
            .map_err(|_| Error::Gateway("Micup Gateway HELLO timed out"))??;

        let mut resuming = resume.is_some();
        if let Some((session_id, sequence)) = resume {
            send(
                &mut socket,
                OP_RESUME,
                json!({ "token": &*self.token, "session_id": session_id, "seq": sequence }),
            )
            .await?;
        } else if let Some(slot) = identify_slot {
            self.write_identify(&mut socket, slot, &mut presence)
                .await?;
        }

        let period = Duration::from_millis(heartbeat_ms);
        let mut heartbeat = interval_at(Instant::now() + period, period);
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut connection = Connection {
            socket,
            heartbeat,
            command_limits: CommandLimits::default(),
            pending_heartbeat: None,
            latency: &self.latency,
        };

        loop {
            self.run_generation(
                &mut connection,
                progress,
                handle,
                observer,
                &mut presence,
                resuming,
            )
            .await?;

            progress.session_id = None;
            progress.sequence = None;
            self.clear_state();
            self.publish_lifecycle(GatewayLifecycle::SessionReset);
            resuming = false;

            let identify = self.wait_for_identify();
            tokio::pin!(identify);
            let slot = loop {
                tokio::select! {
                    slot = &mut identify => break slot?,
                    _ = connection.heartbeat.tick() => connection.tick(None).await?,
                    packet = receive(&mut connection.socket) => {
                        let (packet, _) = packet?;
                        match packet.op {
                            OP_DISPATCH => return Err(Error::Gateway("Micup Gateway dispatched before re-identification")),
                            OP_INVALID_SESSION => return Err(Error::Gateway("unexpected Micup Gateway invalid session")),
                            OP_GATEWAY_ERROR => self.publish_gateway_error(packet.d),
                            opcode => connection.control(opcode, None).await?,
                        }
                    }
                }
            };
            self.write_identify(&mut connection.socket, slot, &mut presence)
                .await?;
        }
    }
}
