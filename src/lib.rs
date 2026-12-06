#![doc = include_str!("../README.md")]

mod discovery;
pub mod easy;
mod error;
pub mod events;
pub mod gateway;
mod identity;
pub mod interaction;
mod logging;
pub mod model;
pub mod rest;
pub mod state;
mod user;
#[cfg(feature = "voice")]
pub mod voice;
mod window;

pub use discovery::{DEFAULT_ORIGIN, Endpoints};
pub use error::{
    ApiError, Error, FieldError, Result, error_code, is_error_code, is_forbidden, is_not_found,
};
pub use gateway::{Event, Session, SessionOptions, Shard, ShardManager, ShardManagerOptions};
pub use identity::{BotInviteOptions, token_id};
pub use logging::{ClientLog, Logger, PermissionDenial};
pub use rest::{RestClient, RestOptions};
pub use state::GatewayState;
pub use user::{MicupUserSession, UserProfileEdit};

use reqwest::header::HeaderValue;
use std::{sync::Arc, time::Duration};

const USER_AGENT: &str = concat!("micup.rs/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, Default)]
pub struct MicupClientOptions {
    pub rest: RestOptions,
    pub logger: Option<Logger>,
}

#[derive(Clone)]
pub struct MicupClient {
    pub rest: RestClient,
    endpoints: Endpoints,
    token: Arc<str>,
    identify: Arc<gateway::IdentifyGate>,
    member_pacing: Arc<tokio::sync::Mutex<gateway::MemberPacing>>,
    bot_user: Arc<tokio::sync::OnceCell<model::User>>,
    application: Arc<tokio::sync::OnceCell<model::Application>>,
}

impl MicupClient {
    pub async fn connect(token: impl AsRef<str>) -> Result<Self> {
        Self::connect_to(DEFAULT_ORIGIN, token).await
    }

    pub async fn connect_to(origin: &str, token: impl AsRef<str>) -> Result<Self> {
        Self::connect_to_with_rest_options(origin, token, RestOptions::default()).await
    }

    pub async fn connect_with_rest_options(
        token: impl AsRef<str>,
        options: RestOptions,
    ) -> Result<Self> {
        Self::connect_to_with_rest_options(DEFAULT_ORIGIN, token, options).await
    }

    pub async fn connect_to_with_rest_options(
        origin: &str,
        token: impl AsRef<str>,
        options: RestOptions,
    ) -> Result<Self> {
        Self::connect_to_with_options(
            origin,
            token,
            MicupClientOptions {
                rest: options,
                ..MicupClientOptions::default()
            },
        )
        .await
    }

    pub async fn connect_with_options(
        token: impl AsRef<str>,
        options: MicupClientOptions,
    ) -> Result<Self> {
        Self::connect_to_with_options(DEFAULT_ORIGIN, token, options).await
    }

    pub async fn connect_to_with_options(
        origin: &str,
        token: impl AsRef<str>,
        options: MicupClientOptions,
    ) -> Result<Self> {
        options.rest.validate()?;
        let token = token.as_ref();
        let authorization = authorization(token, true)?;
        let http = http_client()?;
        let endpoints = Endpoints::discover(&http, origin).await?;

        Ok(Self {
            rest: RestClient::new(http, endpoints.api.clone(), authorization, options.rest)
                .with_logger(options.logger),
            endpoints,
            token: token.into(),
            identify: Arc::default(),
            member_pacing: Arc::default(),
            bot_user: Arc::default(),
            application: Arc::default(),
        })
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    pub async fn recommended_shards(&self) -> Result<u32> {
        use futures_util::TryStreamExt;
        let guild_count = self
            .rest
            .iterate_current_user_guilds()
            .try_fold(0u32, |count, _| {
                std::future::ready(Ok(count.saturating_add(1)))
            })
            .await?;
        let recommended = self.rest.gateway_info().await.map_or(0, |info| info.shards);
        Ok(guild_count.div_ceil(2000).max(recommended).max(1))
    }

    pub fn new_session(&self, options: SessionOptions) -> Result<Session> {
        self.new_session_at_interval(options, gateway::DEFAULT_IDENTIFY_INTERVAL)
    }

    fn new_session_at_interval(
        &self,
        mut options: SessionOptions,
        interval: Duration,
    ) -> Result<Session> {
        if options.logger.is_none() {
            options.logger = self.rest.logger().cloned();
        }
        Session::new(
            &self.endpoints.gateway,
            self.token.clone(),
            self.identify.clone(),
            interval,
            self.member_pacing.clone(),
            options,
            &self.rest,
        )
    }

    /// Opens a Gateway session and drives a single WebSocket connection.
    pub async fn gateway<H, F>(&self, options: SessionOptions, handle: H) -> Result<()>
    where
        H: FnMut(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        self.new_session(options)?.run_once(handle).await
    }
}

fn authorization(token: &str, bot: bool) -> Result<HeaderValue> {
    if token.is_empty() || token.bytes().any(|byte| !byte.is_ascii_graphic()) {
        return Err(Error::Configuration("invalid Micup token"));
    }
    let mut header = if bot {
        HeaderValue::from_str(&format!("Bot {token}"))
    } else {
        HeaderValue::from_str(token)
    }
    .map_err(|_| Error::Configuration("invalid Micup token"))?;
    header.set_sensitive(true);
    Ok(header)
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .build()
        .map_err(Error::http)
}
