use crate::gateway::GatewayLifecycle;
use reqwest::Method;
use std::{fmt, panic::AssertUnwindSafe, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PermissionDenial {
    MissingPermissions,
    MissingAccess,
}

/// Diagnostic metadata. The SDK omits credentials, message bodies and raw API URLs.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum ClientLog {
    Gateway {
        shard_id: u32,
        lifecycle: GatewayLifecycle,
    },
    PermissionDenied {
        method: Method,
        guild_id: Option<String>,
        reason: PermissionDenial,
    },
    HandlerFailed {
        shard_id: u32,
        event: String,
        sequence: Option<u64>,
    },
}

#[derive(Clone)]
pub struct Logger(Arc<dyn Fn(ClientLog) + Send + Sync>);

impl Logger {
    pub fn new(log: impl Fn(ClientLog) + Send + Sync + 'static) -> Self {
        Self(Arc::new(log))
    }

    pub(crate) fn emit(&self, entry: ClientLog) {
        let _ = std::panic::catch_unwind(AssertUnwindSafe(|| (self.0)(entry)));
    }
}

impl fmt::Debug for Logger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Logger").finish_non_exhaustive()
    }
}
