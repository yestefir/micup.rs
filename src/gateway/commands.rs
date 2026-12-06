use super::{
    OP_DISPATCH, OP_HEARTBEAT, OP_HEARTBEAT_ACK, OP_HELLO, OP_IDENTIFY, OP_INVALID_SESSION,
    OP_PRESENCE_UPDATE, OP_RECONNECT, OP_RESUME, requests::Requests, voice::VoiceRegistry,
};
use crate::{Error, Result, window::Window};
use serde_json::{Value, json};
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot},
    time::Instant,
};

const MAX_COMMAND_BYTES: usize = 16_384;
pub(super) const COMMAND_QUEUE: usize = 64;

/// Sends commands to one authenticated Gateway session. Reacquire it after a reconnect or session reset.
#[derive(Clone)]
pub struct GatewaySender {
    pub(super) commands: mpsc::Sender<Command>,
    pub(super) requests: Arc<Requests>,
    pub(super) voice: Arc<VoiceRegistry>,
    pub(super) session_id: Arc<OnceLock<String>>,
}

impl GatewaySender {
    pub fn session_id(&self) -> Option<&str> {
        if self.commands.is_closed() {
            return None;
        }
        self.session_id.get().map(String::as_str)
    }

    /// Waits for the command to be written. The result does not reflect server acceptance.
    pub async fn send(&self, opcode: u8, data: Value) -> Result<()> {
        if matches!(
            opcode,
            OP_DISPATCH
                | OP_HEARTBEAT
                | OP_IDENTIFY
                | OP_RESUME
                | OP_RECONNECT
                | OP_INVALID_SESSION
                | OP_HELLO
                | OP_HEARTBEAT_ACK
        ) {
            return Err(Error::Configuration(
                "Micup Gateway opcode is managed by the session",
            ));
        }
        let packet = encode_packet(opcode, data)?;
        let (result, written) = oneshot::channel();
        self.commands
            .send(Command {
                opcode,
                packet,
                result,
            })
            .await
            .map_err(|_| Error::GatewayDisconnected)?;
        written.await.map_err(|_| Error::GatewayDisconnected)?
    }
}

pub(super) struct Command {
    pub opcode: u8,
    pub packet: String,
    pub result: oneshot::Sender<Result<()>>,
}

pub(super) fn encode_packet(opcode: u8, data: Value) -> Result<String> {
    let packet = json!({"op": opcode, "d": data}).to_string();
    if packet.len() > MAX_COMMAND_BYTES {
        return Err(Error::Configuration(
            "Micup Gateway command exceeded the size limit",
        ));
    }
    Ok(packet)
}

pub(super) struct CommandLimits {
    commands: Window,
    presence: Window,
}

impl Default for CommandLimits {
    fn default() -> Self {
        Self {
            commands: Window::new(540, Duration::from_secs(60)),
            presence: Window::new(5, Duration::from_secs(20)),
        }
    }
}

impl CommandLimits {
    pub fn available(&mut self, opcode: u8, now: Instant) -> Instant {
        let general = self.commands.available(now);
        if opcode == OP_PRESENCE_UPDATE {
            general.max(self.presence.available(now))
        } else {
            general
        }
    }

    pub fn record(&mut self, opcode: u8) {
        let now = Instant::now();
        self.commands.record(now);
        if opcode == OP_PRESENCE_UPDATE {
            self.presence.record(now);
        }
    }
}
