use reqwest::StatusCode;
use serde_json::Value;
use std::{fmt, time::Duration};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Configuration(&'static str),
    #[error("{0}")]
    Discovery(&'static str),
    #[error("Micup HTTP request failed")]
    Http(#[source] reqwest::Error),
    #[error(transparent)]
    Api(#[from] Box<ApiError>),
    #[error("invalid Micup JSON")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Locale(#[from] crate::model::locale::LocaleError),
    #[error("Micup response exceeded the size limit")]
    ResponseTooLarge,
    #[error("invalid Micup upload plan")]
    UploadPlan,
    #[error("the Micup interaction was already acknowledged")]
    InteractionAlreadyAcknowledged,
    #[error("the Micup interaction needs a reply or a deferred message callback")]
    InteractionUnanswered,
    #[error("timed out waiting for a Micup interaction")]
    InteractionWaitTimedOut,
    #[error("the Micup interaction listener fell behind by {0} events")]
    InteractionWaitLagged(u64),
    #[error("Micup task timed out")]
    TaskTimedOut,
    #[error("Micup task panicked")]
    TaskPanicked,
    #[error("Micup attachment upload returned HTTP {0}")]
    UploadFailed(StatusCode),
    #[error("{0}")]
    Gateway(&'static str),
    #[error("Micup Gateway closed with code {0}")]
    GatewayClosed(u16),
    #[error("Micup Gateway closed with code {code}: {reason}")]
    GatewayClosedWithReason { code: u16, reason: String },
    #[error("Micup Gateway is disconnected")]
    GatewayDisconnected,
    #[error("Micup Gateway requested reconnect")]
    GatewayReconnectRequested,
    #[error("Micup shard {shard_id} is not owned by this manager")]
    ShardNotOwned { shard_id: u32 },
    #[error("timed out waiting for Micup Gateway readiness")]
    GatewayReadyTimedOut,
    #[error("Micup Gateway did not answer opcode {0}")]
    GatewayRequestTimedOut(u8),
    #[error("Micup Gateway rate-limited opcode {opcode} for {retry_after:?}")]
    GatewayRateLimited { opcode: u8, retry_after: Duration },
    #[error("Micup refused to join voice in guild {guild_id} ({code})")]
    VoiceRefused { guild_id: String, code: String },
    #[error("the bot lacks View Channel or Connect permission in the Micup voice channel")]
    VoicePermission,
    #[error("Micup voice join is already pending for this guild")]
    VoiceJoinPending,
    #[error("Micup has no active voice connection in this guild")]
    VoiceNotConnected,
    #[error("Micup did not grant the requested voice connection")]
    VoiceGrant,
    #[error("Micup granted voice channel {granted} while channel {requested} was requested")]
    VoiceMoved { requested: String, granted: String },
    #[error("Micup voice join timed out")]
    VoiceJoinTimedOut,
    #[cfg(feature = "voice")]
    #[error("Micup LiveKit {operation} failed")]
    LiveKit { operation: &'static str },
    #[cfg(feature = "voice")]
    #[error("Micup audio I/O failed: {0:?}")]
    AudioIo(std::io::ErrorKind),
    #[cfg(feature = "voice")]
    #[error("FFmpeg did not complete successfully ({0})")]
    Ffmpeg(std::process::ExitStatus),
}

impl Error {
    /// Returns the WebSocket close code when this error came from the Gateway.
    pub const fn gateway_close_code(&self) -> Option<u16> {
        match self {
            Self::GatewayClosed(code) | Self::GatewayClosedWithReason { code, .. } => Some(*code),
            _ => None,
        }
    }

    /// Returns the close reason supplied by the server, if one was present.
    pub fn gateway_close_reason(&self) -> Option<&str> {
        match self {
            Self::GatewayClosedWithReason { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Whether reconnecting with this close code would repeat a fatal protocol error.
    pub const fn is_fatal_gateway_close(&self) -> bool {
        use crate::gateway::close_code;
        matches!(
            self.gateway_close_code(),
            Some(
                close_code::UNKNOWN_OPCODE
                    | close_code::DECODE_ERROR
                    | close_code::NOT_AUTHENTICATED
                    | close_code::AUTHENTICATION_FAILED
                    | close_code::ALREADY_AUTHENTICATED
                    | close_code::INVALID_SHARD
                    | close_code::SHARDING_REQUIRED
                    | close_code::INVALID_API_VERSION
            )
        )
    }

    /// Whether this close code requires a fresh Gateway session before reconnecting.
    pub const fn resets_gateway_session(&self) -> bool {
        use crate::gateway::close_code;
        matches!(
            self.gateway_close_code(),
            Some(close_code::INVALID_SEQUENCE | close_code::SESSION_TIMEOUT)
        )
    }

    pub(crate) fn http(error: reqwest::Error) -> Self {
        Self::Http(error.without_url())
    }
}

#[derive(Clone)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: Option<String>,
    pub message: Option<String>,
    pub errors: Option<Value>,
    pub retry_after: Option<Duration>,
}

impl fmt::Debug for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ApiError")
            .field("status", &self.status)
            .field("retry_after", &self.retry_after)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Micup API returned HTTP {}", self.status)
    }
}

impl std::error::Error for ApiError {}

#[cfg(test)]
mod tests {
    use super::Error;
    use crate::gateway::close_code;

    #[test]
    fn classifies_gateway_close_codes_like_the_other_sdks() {
        let fatal = Error::GatewayClosed(close_code::AUTHENTICATION_FAILED);
        assert_eq!(fatal.gateway_close_code(), Some(4004));
        assert!(fatal.is_fatal_gateway_close());
        assert!(!fatal.resets_gateway_session());

        let reset = Error::GatewayClosed(close_code::INVALID_SEQUENCE);
        assert!(!reset.is_fatal_gateway_close());
        assert!(reset.resets_gateway_session());

        let retryable = Error::GatewayClosed(close_code::UNKNOWN_ERROR);
        assert_eq!(retryable.gateway_close_code(), Some(4000));
        assert!(!retryable.is_fatal_gateway_close());
        assert!(!retryable.resets_gateway_session());

        let reason = Error::GatewayClosedWithReason {
            code: close_code::UNKNOWN_ERROR,
            reason: "maintenance".into(),
        };
        assert_eq!(reason.gateway_close_reason(), Some("maintenance"));
        assert_eq!(reason.gateway_close_code(), Some(4000));

        let other = Error::VoiceGrant;
        assert_eq!(other.gateway_close_code(), None);
        assert!(!other.is_fatal_gateway_close());
        assert!(!other.resets_gateway_session());
        assert_eq!(other.gateway_close_reason(), None);
    }
}
