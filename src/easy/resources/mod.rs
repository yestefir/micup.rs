//! REST-backed objects with access to the client's Gateway caches.

mod channel;
mod guild;
mod member;
mod message;
mod user;

pub use member::MemberResource;

use crate::{
    GatewayState, MicupClient, RestClient, Result, Shard, ShardManager,
    events::{MessageUpdate, ReactionEvent},
    model::{Channel, Guild, Media, Message, User},
};
use std::{collections::BTreeMap, ops::Deref, sync::Arc};

pub type UserResource = Resource<User>;
pub type GuildResource = Resource<Guild>;
pub type ChannelResource = Resource<Channel>;
pub type MessageResource = Resource<Message>;
pub type MessageUpdateResource = Resource<MessageUpdate>;
pub type ReactionResource = Resource<ReactionEvent>;

#[derive(Clone)]
pub struct Resources(Arc<Context>);

struct Context {
    rest: RestClient,
    media: Option<Media>,
    shard_count: u32,
    states: BTreeMap<u32, GatewayState>,
}

impl Resources {
    pub(super) fn new(core: &MicupClient, gateway: Option<&ShardManager>) -> Self {
        let states = gateway
            .into_iter()
            .flat_map(ShardManager::sessions)
            .map(|session| (session.shard().id, session.state().clone()))
            .collect();
        Self(Arc::new(Context {
            rest: core.rest.clone(),
            media: core.media(),
            shard_count: gateway.map_or(0, ShardManager::shard_count),
            states,
        }))
    }

    pub fn rest(&self) -> &RestClient {
        &self.0.rest
    }

    pub fn media(&self) -> Option<&Media> {
        self.0.media.as_ref()
    }

    pub fn bind<T>(&self, raw: T) -> Resource<T> {
        Resource {
            resources: self.clone(),
            raw,
        }
    }

    pub async fn fetch_user(&self, id: &str) -> Result<UserResource> {
        self.rest().get_user(id).await.map(|user| self.bind(user))
    }

    pub async fn fetch_guild(&self, id: &str) -> Result<GuildResource> {
        self.rest()
            .get_guild(id)
            .await
            .map(|guild| self.bind(guild))
    }

    pub async fn fetch_channel(&self, id: &str) -> Result<ChannelResource> {
        self.rest()
            .get_channel(id)
            .await
            .map(|channel| self.bind(channel))
    }

    pub async fn fetch_message(&self, channel: &str, id: &str) -> Result<MessageResource> {
        self.rest()
            .get_message(channel, id)
            .await
            .map(|message| self.bind(message))
    }

    pub fn guild(&self, id: &str) -> Option<GuildResource> {
        self.guild_state(id)?
            .guild(id)
            .map(|guild| self.bind(guild))
    }

    pub fn channel(&self, id: &str) -> Option<ChannelResource> {
        self.0
            .states
            .values()
            .find_map(|state| state.channel(id))
            .map(|channel| self.bind(channel))
    }

    fn guild_state(&self, id: &str) -> Option<&GatewayState> {
        let shard = Shard::for_guild(id.parse().ok()?, self.0.shard_count)?;
        self.0.states.get(&shard)
    }
}

#[derive(Clone)]
pub struct Resource<T> {
    resources: Resources,
    raw: T,
}

impl<T> Resource<T> {
    pub fn raw(&self) -> &T {
        &self.raw
    }

    pub fn into_raw(self) -> T {
        self.raw
    }

    pub fn resources(&self) -> &Resources {
        &self.resources
    }

    fn rest(&self) -> &RestClient {
        self.resources.rest()
    }
}

impl<T> Deref for Resource<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.raw
    }
}
