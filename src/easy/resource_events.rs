use super::{
    Client,
    resources::{GuildResource, MemberResource, MessageResource, Resource, Resources},
};
use crate::{
    Error, Event, Result,
    events::{EventType, GuildEvent, GuildMember, HandlerId, MESSAGE_CREATE},
};
use serde::de::DeserializeOwned;
use std::{future::Future, sync::Arc};

impl Client {
    /// Attaches the REST and cache context to a typed Gateway payload.
    pub fn on_resource<T, H, F>(&self, event_type: EventType<T>, handler: H) -> HandlerId
    where
        T: DeserializeOwned + 'static,
        H: Fn(Resource<T>, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.on_projected(
            event_type,
            |resources, payload| Ok(resources.bind(payload)),
            handler,
        )
    }

    pub fn on_message<H, F>(&self, handler: H) -> HandlerId
    where
        H: Fn(MessageResource, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.on_projected(
            MESSAGE_CREATE,
            |resources, payload| Ok(resources.bind(payload.message)),
            handler,
        )
    }

    pub fn on_guild<H, F>(&self, event_type: EventType<GuildEvent>, handler: H) -> HandlerId
    where
        H: Fn(GuildResource, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.on_projected(
            event_type,
            |resources, payload| Ok(resources.bind(payload.guild)),
            handler,
        )
    }

    pub fn on_member<H, F>(&self, event_type: EventType<GuildMember>, handler: H) -> HandlerId
    where
        H: Fn(MemberResource, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.on_projected(
            event_type,
            |resources, payload| {
                let user = payload
                    .member
                    .user
                    .as_ref()
                    .map(|user| user.id.clone())
                    .ok_or(Error::Gateway("Micup member dispatch omitted the user"))?;
                Ok(resources.bind_member(&payload.guild_id, &user, payload.member))
            },
            handler,
        )
    }

    fn on_projected<T, R, P, H, F>(
        &self,
        event_type: EventType<T>,
        project: P,
        handler: H,
    ) -> HandlerId
    where
        T: DeserializeOwned + 'static,
        R: 'static,
        P: Fn(&Resources, T) -> Result<R> + Send + Sync + 'static,
        H: Fn(R, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let resources = self.resources.clone();
        self.events.on(event_type, move |payload, event| {
            let response = project(&resources, payload).map(|resource| handler(resource, event));
            async move { response?.await }
        })
    }
}
