use reqwest::StatusCode;
use serde::Deserialize;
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

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct FieldError {
    pub path: String,
    pub code: String,
    pub message: String,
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
    pub errors: Vec<FieldError>,
    pub retry_after: Option<Duration>,
    pub request_id: Option<String>,
    pub global: bool,
}

impl ApiError {
    pub fn is_not_found(&self) -> bool {
        self.status == StatusCode::NOT_FOUND
    }

    pub fn is_forbidden(&self) -> bool {
        self.status == StatusCode::FORBIDDEN
    }

    pub fn is_rate_limited(&self) -> bool {
        self.status == StatusCode::TOO_MANY_REQUESTS
    }

    pub fn has_field_code(&self, code: &str) -> bool {
        self.errors.iter().any(|field| field.code == code)
    }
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
        write!(f, "Micup API returned HTTP {}", self.status)?;
        if let Some(code) = &self.code {
            write!(f, " ({code})")?;
        }
        if let Some(message) = &self.message {
            write!(f, ": {message}")?;
        }
        for field in &self.errors {
            write!(f, "; {}: {}", field.path, field.message)?;
        }
        if let Some(request_id) = &self.request_id {
            write!(f, " request {request_id}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ApiError {}

pub fn error_code(error: &Error) -> Option<&str> {
    match error {
        Error::Api(error) => error.code.as_deref(),
        _ => None,
    }
}

pub fn is_error_code(error: &Error, codes: &[&str]) -> bool {
    error_code(error).is_some_and(|code| codes.contains(&code))
}

pub fn is_not_found(error: &Error) -> bool {
    matches!(error, Error::Api(error) if error.is_not_found())
}

pub fn is_forbidden(error: &Error) -> bool {
    matches!(error, Error::Api(error) if error.is_forbidden())
}

#[cfg(test)]
mod tests {
    use super::{
        ApiError, Error, FieldError, error_code, is_error_code, is_forbidden, is_not_found,
    };
    use crate::gateway::close_code;
    use reqwest::StatusCode;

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

    #[test]
    fn classifies_api_errors_and_field_codes() {
        let api = ApiError {
            status: StatusCode::FORBIDDEN,
            code: Some("MISSING_ACCESS".into()),
            message: None,
            errors: vec![FieldError {
                path: "guild_id".into(),
                code: "INVALID_ID".into(),
                message: "invalid ID".into(),
            }],
            retry_after: None,
            request_id: None,
            global: false,
        };
        assert!(api.is_forbidden());
        assert!(!api.is_not_found());
        assert!(api.has_field_code("INVALID_ID"));

        let error = Error::Api(Box::new(api));
        assert_eq!(error_code(&error), Some("MISSING_ACCESS"));
        assert!(is_error_code(&error, &["MISSING_ACCESS", "UNKNOWN_GUILD"]));
        assert!(is_forbidden(&error));
        assert!(!is_not_found(&error));
    }
}
