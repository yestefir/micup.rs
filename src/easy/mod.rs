//! An application client that combines the REST API, shards, and event handlers.

mod commands;
mod dispatch;
mod paginate;
mod resource_events;
pub mod resources;
mod routes;
mod slash;
mod startup;
mod wait;

pub use commands::{CommandSync, CommandSyncOptions};
pub use dispatch::{ErrorReply, ErrorReplyHandler, HandlerErrors};
pub use paginate::{
    PageLabels, PageTarget, PaginateOptions, PaginateReason, PaginateResult, Paginator,
};
pub use slash::{SlashCommand, Subcommand, SubcommandGroup};

use crate::{
    DEFAULT_ORIGIN, Error, Event, Logger, MicupClient, MicupClientOptions, RestClient, RestOptions,
    Result, Session, SessionOptions, ShardManager,
    events::{EventMux, InteractionRouter},
    interaction::InteractionContext,
    model::{
        Channel, CommandDefinition, CustomStatus, Guild, Interaction, Permissions, Presence,
        PresenceStatus, User, locale::MessageCatalog,
    },
};
use resources::Resources;
use serde_json::Value;
use std::{
    borrow::Cow,
    sync::{Arc, Mutex as SyncMutex},
    time::Duration,
};
use tokio::{
    sync::{Mutex, broadcast},
    time::Instant,
};

#[derive(Clone, Copy, Debug)]
pub enum Shards {
    Disabled,
    Fixed(u32),
    Automatic,
}

#[derive(Clone, Debug)]
pub struct ClientOptions {
    pub shards: Shards,
    pub session: SessionOptions,
    pub catalog: Option<MessageCatalog>,
    /// Used when `connect` constructs the underlying REST client.
    pub rest: RestOptions,
    /// Synchronizes the command definitions after every shard first becomes ready.
    pub register_on_start: Option<CommandSyncOptions>,
    pub logger: Option<Logger>,
    pub handler_errors: HandlerErrors,
    pub error_reply: ErrorReply,
    pub ready_timeout: Duration,
    pub localize_commands: bool,
}

impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            shards: Shards::Fixed(1),
            session: SessionOptions::default(),
            catalog: None,
            rest: RestOptions::default(),
            register_on_start: None,
            logger: None,
            handler_errors: HandlerErrors::default(),
            error_reply: ErrorReply::default(),
            ready_timeout: Duration::from_secs(15),
            localize_commands: true,
        }
    }
}

pub struct Client {
    core: MicupClient,
    gateway: Option<ShardManager>,
    resources: Resources,
    events: EventMux,
    routes: InteractionRouter,
    catalog: Option<MessageCatalog>,
    definitions: Vec<CommandDefinition>,
    register_on_start: Option<CommandSyncOptions>,
    command_sync: Mutex<()>,
    running: Mutex<()>,
    started_at: SyncMutex<Option<Instant>>,
    shutdown: broadcast::Sender<()>,
    interactions: broadcast::Sender<Arc<Interaction>>,
    handler_errors: HandlerErrors,
    error_reply: ErrorReply,
    ready_timeout: Duration,
    localize_commands: bool,
    on_handler_error: Option<dispatch::HandlerErrorCallback>,
}

impl Client {
    pub async fn connect(token: impl AsRef<str>, options: ClientOptions) -> Result<Self> {
        Self::connect_to(DEFAULT_ORIGIN, token, options).await
    }

    pub async fn connect_to(
        origin: &str,
        token: impl AsRef<str>,
        options: ClientOptions,
    ) -> Result<Self> {
        let core = MicupClient::connect_to_with_options(
            origin,
            token,
            MicupClientOptions {
                rest: options.rest,
                logger: options.logger.clone(),
            },
        )
        .await?;
        Self::from_core(core, options).await
    }

    pub async fn from_core(mut core: MicupClient, options: ClientOptions) -> Result<Self> {
        if let Some(logger) = options.logger {
            core.rest = core.rest.with_logger(Some(logger));
        }
        let gateway = match options.shards {
            Shards::Disabled => None,
            Shards::Fixed(count) => Some(core.new_shard_manager(count, options.session)?),
            Shards::Automatic => {
                Some(core.new_shard_manager(core.recommended_shards().await?, options.session)?)
            }
        };
        let resources = Resources::new(&core, gateway.as_ref());
        Ok(Self {
            core,
            gateway,
            resources,
            events: EventMux::default(),
            routes: InteractionRouter::default(),
            catalog: options.catalog,
            definitions: Vec::new(),
            register_on_start: options.register_on_start,
            command_sync: Mutex::new(()),
            running: Mutex::new(()),
            started_at: SyncMutex::new(None),
            shutdown: broadcast::channel(1).0,
            interactions: broadcast::channel(128).0,
            handler_errors: options.handler_errors,
            error_reply: options.error_reply,
            ready_timeout: options.ready_timeout,
            localize_commands: options.localize_commands,
            on_handler_error: None,
        })
    }

    pub fn core(&self) -> &MicupClient {
        &self.core
    }
    pub fn rest(&self) -> &RestClient {
        &self.core.rest
    }

    /// Clonable access to REST-backed resources and the live shard caches.
    pub fn resources(&self) -> &Resources {
        &self.resources
    }
    pub fn events(&self) -> &EventMux {
        &self.events
    }
    pub fn routes(&mut self) -> &mut InteractionRouter {
        &mut self.routes
    }
    pub fn catalog(&self) -> Option<&MessageCatalog> {
        self.catalog.as_ref()
    }

    pub fn text<'a>(
        &'a self,
        locale: Option<&str>,
        key: &'a str,
        values: &[Value],
    ) -> Result<Cow<'a, str>> {
        let catalog = self.catalog().ok_or(Error::Configuration(
            "no Micup message catalog is configured",
        ))?;
        Ok(catalog.format_in(locale, key, values))
    }

    pub async fn user(&self) -> Result<&User> {
        self.core.bot_user().await
    }

    pub fn sessions(&self) -> &[Session] {
        self.gateway.as_ref().map_or(&[], ShardManager::sessions)
    }
    pub fn is_ready(&self) -> bool {
        self.gateway.as_ref().is_none_or(ShardManager::is_ready)
    }

    pub fn latency(&self) -> Option<Duration> {
        self.gateway.as_ref()?.latency()
    }

    pub fn uptime(&self) -> Option<Duration> {
        self.started_at
            .lock()
            .expect("client start lock poisoned")
            .map(|at| at.elapsed())
    }

    pub fn session_for(&self, guild: &str) -> Option<&Session> {
        self.gateway
            .as_ref()?
            .session_for_guild(guild.parse().ok()?)
    }

    pub fn guild_count(&self) -> usize {
        self.gateway.as_ref().map_or(0, ShardManager::guild_count)
    }

    pub fn guild(&self, id: &str) -> Option<Guild> {
        self.session_for(id)?.state().guild(id)
    }

    pub fn channel(&self, id: &str) -> Option<Channel> {
        self.sessions()
            .iter()
            .find_map(|session| session.state().channel(id))
    }

    pub fn permissions_for(
        &self,
        guild: &str,
        user: &str,
        channel: Option<&str>,
    ) -> Option<Permissions> {
        self.session_for(guild)?
            .state()
            .permissions(guild, user, channel)
    }

    pub fn interaction(&self, interaction: Interaction) -> InteractionContext {
        self.rest().interaction(interaction)
    }

    pub fn update_presence(&self, presence: Presence) -> Result<()> {
        self.gateway
            .as_ref()
            .ok_or(Error::GatewayDisconnected)?
            .update_presence(presence)
    }

    pub fn set_status(&self, status: PresenceStatus) -> Result<()> {
        self.gateway
            .as_ref()
            .ok_or(Error::GatewayDisconnected)?
            .set_status(status)
    }

    pub fn set_custom_status(&self, status: Option<CustomStatus>) -> Result<()> {
        self.gateway
            .as_ref()
            .ok_or(Error::GatewayDisconnected)?
            .set_custom_status(status)
    }

    /// Runs all configured shards. Dropping the future or calling `stop` cancels them.
    pub async fn run(&self) -> Result<()> {
        let _running = self
            .running
            .try_lock()
            .map_err(|_| Error::Configuration("the Micup client is already running"))?;
        let mut shutdown = self.shutdown.subscribe();
        *self.started_at.lock().expect("client start lock poisoned") = Some(Instant::now());
        let _run = RunGuard(self);
        let Some(gateway) = &self.gateway else {
            return tokio::select! {
                result = self.register_startup_commands() => result,
                _ = shutdown.recv() => Ok(()),
            };
        };
        let observe = |event: &Event| self.publish_interaction(event);
        tokio::select! {
            result = gateway.run_observed(|event| self.dispatch_handlers(event), Some(&observe)) => result,
            _ = shutdown.recv() => Ok(()),
            result = async { self.register_startup_commands().await?; std::future::pending().await } => result,
        }
    }

    pub fn stop(&self) {
        let _ = self.shutdown.send(());
    }
}

struct RunGuard<'a>(&'a Client);

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        self.0.stop();
        *self
            .0
            .started_at
            .lock()
            .expect("client start lock poisoned") = None;
    }
}
