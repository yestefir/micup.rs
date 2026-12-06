use super::{
    DispatchObserver, GatewayLifecycle, Progress, Session, connection::Connection,
    dispatch::DispatchQueue, presence::active_payload,
};
use crate::{
    Error, Result,
    gateway::{
        Event, GatewaySender, OP_DISPATCH, OP_GATEWAY_ERROR, OP_INVALID_SESSION,
        OP_PRESENCE_UPDATE, READY, RESUMED,
        commands::{COMMAND_QUEUE, Command},
        requests::Requests,
        socket::{receive, write_packet},
        voice::VoiceRegistry,
    },
};
use serde_json::Value;
use std::{
    collections::VecDeque,
    future::Future,
    sync::{Arc, OnceLock},
};
use tokio::{
    sync::{Notify, mpsc, watch},
    time::{Instant, sleep_until},
};

struct GenerationGuard<'a> {
    session: &'a Session,
    requests: &'a Requests,
    voice: &'a VoiceRegistry,
}

impl Drop for GenerationGuard<'_> {
    fn drop(&mut self) {
        self.session.ready.send_replace(false);
        self.session
            .connection
            .lock()
            .expect("connection lock poisoned")
            .take();
        self.requests.close();
        self.voice.close();
    }
}

impl Session {
    /// Drives the authenticated session until INVALID_SESSION or a connection error.
    pub(super) async fn run_generation<H, F>(
        &self,
        connection: &mut Connection<'_>,
        progress: &mut Progress,
        handle: &mut H,
        observer: Option<DispatchObserver<'_>>,
        presence: &mut watch::Receiver<Option<Value>>,
        resuming: bool,
    ) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        let (sender, mut commands) = mpsc::channel(COMMAND_QUEUE);
        let requests = Arc::new(Requests::new(self.member_pacing.clone()));
        let voice = Arc::new(VoiceRegistry::new(
            self.state.clone(),
            self.voice_events.clone(),
        ));
        let live_session_id = Arc::new(OnceLock::new());
        let live_sender = GatewaySender {
            commands: sender,
            requests: requests.clone(),
            voice: voice.clone(),
            session_id: live_session_id.clone(),
        };
        *self.connection.lock().expect("connection lock poisoned") = Some(live_sender.clone());
        let _generation = GenerationGuard {
            session: self,
            requests: &requests,
            voice: &voice,
        };
        let mut pending = VecDeque::<Command>::new();
        let mut queue = DispatchQueue::new(self.options.dispatch);
        let inventory_task = async {
            if let Some(inventory) = &self.inventory {
                inventory
                    .run(&self.rest, || live_session_id.get().is_some())
                    .await;
            }
            std::future::pending::<()>().await;
        };
        tokio::pin!(inventory_task);
        let presence_ready = Notify::new();
        let presence_task = async {
            presence_ready.notified().await;
            let mut publish = resuming;
            loop {
                if !publish {
                    presence
                        .changed()
                        .await
                        .map_err(|_| Error::GatewayDisconnected)?;
                }
                publish = false;
                let desired = presence.borrow_and_update().clone();
                if let Some(desired) = desired {
                    live_sender
                        .send(OP_PRESENCE_UPDATE, active_payload(desired))
                        .await?;
                }
            }
        };
        tokio::pin!(presence_task);

        loop {
            while let Some((event, bytes)) = queue.next_ready() {
                let session_id = if event.name == READY {
                    Some(
                        event.data["session_id"]
                            .as_str()
                            .filter(|id| !id.is_empty())
                            .ok_or(Error::Gateway("Micup READY did not include a session ID"))?
                            .to_owned(),
                    )
                } else {
                    None
                };
                let live_id = match event.name.as_str() {
                    READY => session_id.as_ref(),
                    RESUMED => progress.session_id.as_ref(),
                    _ => None,
                };
                if let Some(id) = live_id {
                    let _ = live_session_id.set(id.clone());
                    presence_ready.notify_one();
                }
                voice.apply_cache(&event);
                if let Some(inventory) = &self.inventory {
                    inventory.observe(&event);
                }
                if live_id.is_some() {
                    self.ready.send_replace(true);
                    self.publish_lifecycle(GatewayLifecycle::Ready {
                        resumed: event.name == RESUMED,
                    });
                }
                let sequence = event.sequence;
                let ready = matches!(event.name.as_str(), READY | RESUMED);
                queue.start(handle(event), sequence, session_id, ready, bytes);
            }
            pending.retain(|command| !command.result.is_closed());
            let now = Instant::now();
            let next_command = pending
                .iter()
                .enumerate()
                .map(|(index, command)| {
                    (
                        index,
                        connection.command_limits.available(command.opcode, now),
                    )
                })
                .min_by_key(|&(_, available)| available);
            tokio::select! {
                result = &mut presence_task => return result,
                _ = &mut inventory_task, if self.inventory.is_some() => {},
                command = commands.recv(), if pending.len() < COMMAND_QUEUE => {
                    if let Some(command) = command {
                        pending.push_back(command);
                    }
                }
                _ = async { sleep_until(next_command.expect("queued command").1).await }, if next_command.is_some() => {
                    let command = pending.remove(next_command.expect("queued command").0).expect("queued command");
                    if !command.result.is_closed() {
                        connection.command_limits.record(command.opcode);
                        let result = write_packet(&mut connection.socket, command.packet).await;
                        if result.is_err() {
                            let _ = command.result.send(Err(Error::GatewayDisconnected));
                            return result;
                        }
                        let _ = command.result.send(Ok(()));
                    }
                }
                result = queue.completed(progress), if queue.is_running() => result?,
                _ = connection.heartbeat.tick() => connection.tick(progress.sequence).await?,
                packet = receive(&mut connection.socket) => {
                    let (packet, bytes) = packet?;
                    match packet.op {
                        OP_INVALID_SESSION => return Ok(()),
                        OP_GATEWAY_ERROR => {
                            voice.refuse(&packet.d);
                            self.publish_gateway_error(packet.d);
                        }
                        OP_DISPATCH => {
                            let name = packet.t.filter(|name| !name.is_empty())
                                .ok_or(Error::Gateway("Micup Gateway dispatch has no name"))?;
                            queue.check_capacity(bytes)?;
                            requests.dispatch(&name, &packet.d);
                            voice.dispatch(&name, &packet.d);
                            let event = Event { name, data: packet.d, sequence: packet.s, shard_id: self.options.shard.id };
                            if let Some(observe) = observer { observe(&event); }
                            queue.enqueue(event, bytes);
                        }
                        opcode => connection.control(opcode, progress.sequence).await?,
                    }
                }
            }
        }
    }
}
