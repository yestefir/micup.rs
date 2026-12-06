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
    #[error("Micup response exceeded the size limit")]
    ResponseTooLarge,
    #[error("{0}")]
    Gateway(&'static str),
    #[error("Micup Gateway closed with code {0}")]
    GatewayClosed(u16),
}

impl Error {
    pub(crate) fn http(error: reqwest::Error) -> Self {
        Self::Http(error.without_url())
    }
}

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
