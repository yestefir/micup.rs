use super::Client;
use crate::{RestClient, Result, interaction::InteractionContext, model::Interaction};
use std::future::Future;

impl Client {
    pub fn command<F, Fut>(&mut self, path: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes
            .command(path, with_context(self.core.rest.clone(), handler))
    }

    pub fn autocomplete<F, Fut>(&mut self, path: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes
            .autocomplete(path, with_context(self.core.rest.clone(), handler))
    }

    pub fn component<F, Fut>(&mut self, custom_id: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes
            .component(custom_id, with_context(self.core.rest.clone(), handler))
    }

    pub fn modal<F, Fut>(&mut self, custom_id: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes
            .modal(custom_id, with_context(self.core.rest.clone(), handler))
    }
}

fn with_context<F, Fut>(rest: RestClient, handler: F) -> impl Fn(Interaction) -> Fut
where
    F: Fn(InteractionContext) -> Fut,
{
    move |interaction| handler(rest.interaction(interaction))
}
