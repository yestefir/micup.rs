#![doc = include_str!("../README.md")]

mod discovery;
mod error;
pub mod gateway;
pub mod model;
pub mod rest;

pub use discovery::{DEFAULT_ORIGIN, Endpoints};
pub use error::{ApiError, Error, Result};
pub use gateway::{Event, Session, SessionOptions, Shard, ShardManager};
pub use rest::RestClient;

use reqwest::header::HeaderValue;
use std::{sync::Arc, time::Duration};

const USER_AGENT: &str = concat!("micup.rs/", env!("CARGO_PKG_VERSION"));

#[derive(Clone)]
pub struct MicupClient {
    pub rest: RestClient,
    endpoints: Endpoints,
    token: Arc<str>,
    identify: Arc<gateway::IdentifyGate>,
}

impl MicupClient {
    pub async fn connect(token: impl AsRef<str>) -> Result<Self> {
        Self::connect_to(DEFAULT_ORIGIN, token).await
    }

    pub async fn connect_to(origin: &str, token: impl AsRef<str>) -> Result<Self> {
        let token = token.as_ref();
        if token.is_empty() || token.bytes().any(|byte| !byte.is_ascii_graphic()) {
            return Err(Error::Configuration("invalid Micup bot token"));
        }
        let mut authorization = HeaderValue::from_str(&format!("Bot {token}"))
            .map_err(|_| Error::Configuration("invalid Micup bot token"))?;
        authorization.set_sensitive(true);

        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent(USER_AGENT)
            .build()
            .map_err(Error::http)?;
        let endpoints = Endpoints::discover(&http, origin).await?;

        Ok(Self {
            rest: RestClient::new(http, endpoints.api.clone(), authorization),
            endpoints,
            token: token.into(),
            identify: Arc::default(),
        })
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    pub fn new_session(&self, options: SessionOptions) -> Result<Session> {
        Session::new(
            &self.endpoints.gateway,
            self.token.clone(),
            self.identify.clone(),
            options,
        )
    }

    /// Creates sessions for all shards, applying the supplied options to each one.
    pub fn new_shard_manager(&self, count: u32, options: SessionOptions) -> Result<ShardManager> {
        if count == 0 {
            return Err(Error::Configuration("invalid Micup shard count"));
        }
        let sessions = (0..count)
            .map(|id| {
                self.new_session(SessionOptions {
                    shard: Shard { id, count },
                    ..options.clone()
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(ShardManager { sessions })
    }
}
