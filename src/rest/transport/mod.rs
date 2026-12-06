mod request;

use super::{Method, rate_limits::RateLimits, rejections::Rejections};
use crate::{Error, Logger, Result};
use reqwest::{Url, header::HeaderValue};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct RestOptions {
    /// Includes the initial attempt. Micup supports one to five attempts.
    pub max_attempts: u8,
    /// Repeated 401, 403, or 404 responses short-circuit that route for one minute.
    /// Set to zero to disable the rejection guard.
    pub rejected_request_limit: u32,
}

impl Default for RestOptions {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            rejected_request_limit: 5,
        }
    }
}

impl RestOptions {
    pub(crate) fn validate(self) -> Result<()> {
        if !(1..=5).contains(&self.max_attempts) {
            return Err(Error::Configuration(
                "Micup REST attempts must be between one and five",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RequestOptions<'a> {
    pub query: &'a [(&'a str, &'a str)],
    pub audit_reason: Option<&'a str>,
    pub anonymous: bool,
    /// Set for a request with a server-side idempotency guarantee.
    pub idempotent: bool,
}

#[derive(Clone)]
pub struct RestClient {
    pub(super) http: reqwest::Client,
    api: Url,
    authorization: HeaderValue,
    limits: Arc<Mutex<RateLimits>>,
    options: RestOptions,
    rejections: Arc<Mutex<Rejections>>,
    logger: Option<Logger>,
}

impl RestClient {
    pub(crate) fn new(
        http: reqwest::Client,
        mut api: Url,
        authorization: HeaderValue,
        options: RestOptions,
    ) -> Self {
        let versioned = api
            .path_segments()
            .and_then(|mut segments| segments.rfind(|part| !part.is_empty()))
            == Some("v1");
        if !versioned {
            api.path_segments_mut()
                .expect("validated HTTP API URL")
                .pop_if_empty()
                .push("v1");
        }
        Self {
            http,
            api,
            authorization,
            limits: Arc::default(),
            options,
            rejections: Arc::default(),
            logger: None,
        }
    }

    pub fn options(&self) -> RestOptions {
        self.options
    }

    /// Shares the same HTTP transport and rate-limit state with the originating client.
    pub fn with_logger(mut self, logger: Option<Logger>) -> Self {
        self.logger = logger;
        self
    }

    pub(crate) fn logger(&self) -> Option<&Logger> {
        self.logger.as_ref()
    }

    /// Sends JSON to the discovered API. Each path segment is encoded individually.
    /// Empty responses deserialize as JSON null, which can be read as `()`.
    pub async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &[&str],
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<T> {
        self.request_with(
            method,
            path,
            body,
            RequestOptions {
                query,
                ..RequestOptions::default()
            },
        )
        .await
    }

    pub async fn request_with<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &[&str],
        body: Option<&Value>,
        options: RequestOptions<'_>,
    ) -> Result<T> {
        if body.is_some() && matches!(method, Method::GET | Method::HEAD) {
            return Err(Error::Configuration(
                "Micup GET and HEAD requests cannot include a body",
            ));
        }
        self.request_payload(method, path, options, |request| {
            Ok(match body {
                Some(body) => request.json(body),
                None => request,
            })
        })
        .await
    }

    pub(super) async fn audited<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &[&str],
        body: Option<&Value>,
        reason: Option<&str>,
    ) -> Result<T> {
        self.request_with(
            method,
            path,
            body,
            RequestOptions {
                audit_reason: reason,
                ..RequestOptions::default()
            },
        )
        .await
    }

    pub(super) async fn audited_empty(
        &self,
        method: Method,
        path: &[&str],
        body: Option<&Value>,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited::<Value>(method, path, body, reason)
            .await
            .map(|_| ())
    }
}
