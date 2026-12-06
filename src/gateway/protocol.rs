use crate::Result;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{fmt, sync::Arc};

pub const READY: &str = "READY";
pub const RESUMED: &str = "RESUMED";
pub const MESSAGE_CREATE: &str = "MESSAGE_CREATE";
pub const INTERACTION_CREATE: &str = "INTERACTION_CREATE";

pub(super) const MAX_MESSAGE: usize = 8 << 20;
pub(super) const MAX_DISPATCH_QUEUE: usize = 128;
pub(super) const MAX_DISPATCH_BYTES: usize = 16 << 20;
/// A Gateway dispatch. Use `decode` with an SDK model or your own payload type.
#[derive(Clone)]
pub struct Event {
    pub name: String,
    pub data: Value,
    pub sequence: Option<u64>,
    pub shard_id: u32,
}

impl Event {
    pub fn decode<T: DeserializeOwned>(&self) -> Result<T> {
        Ok(T::deserialize(&self.data)?)
    }
}

/// A server error packet received on a Gateway connection.
#[derive(Clone)]
pub struct GatewayError {
    pub shard_id: u32,
    pub data: Arc<Value>,
}

impl GatewayError {
    pub fn code(&self) -> Option<&str> {
        self.data["code"].as_str()
    }

    pub fn message(&self) -> Option<&str> {
        self.data["message"].as_str()
    }
}

impl fmt::Debug for GatewayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GatewayError")
            .field("shard_id", &self.shard_id)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
pub(super) struct Packet {
    pub(super) op: u8,
    #[serde(default)]
    pub(super) d: Value,
    pub(super) s: Option<u64>,
    pub(super) t: Option<String>,
}
