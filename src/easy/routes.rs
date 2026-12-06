use super::{Client, ErrorReply};
use crate::{
    RestClient, Result,
    interaction::{InteractionContext, ReplyState},
    model::{Interaction, MessageBody, locale::MessageCatalog},
};
use futures_util::future::BoxFuture;
use std::future::Future;

impl Client {
    pub fn command<F, Fut>(&mut self, path: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes.command(
            path,
            with_context(
                self.core.rest.clone(),
                self.error_reply.clone(),
                self.catalog.clone(),
                handler,
            ),
        )
    }

    pub fn autocomplete<F, Fut>(&mut self, path: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes.autocomplete(
            path,
            with_context(
                self.core.rest.clone(),
                self.error_reply.clone(),
                self.catalog.clone(),
                handler,
            ),
        )
    }

    pub fn component<F, Fut>(&mut self, custom_id: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes.component(
            custom_id,
            with_context(
                self.core.rest.clone(),
                self.error_reply.clone(),
                self.catalog.clone(),
                handler,
            ),
        )
    }

    pub fn modal<F, Fut>(&mut self, custom_id: &str, handler: F) -> Result<()>
    where
        F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.routes.modal(
            custom_id,
            with_context(
                self.core.rest.clone(),
                self.error_reply.clone(),
                self.catalog.clone(),
                handler,
            ),
        )
    }
}

fn with_context<F, Fut>(
    rest: RestClient,
    error_reply: ErrorReply,
    catalog: Option<MessageCatalog>,
    handler: F,
) -> impl Fn(Interaction) -> BoxFuture<'static, Result<()>> + Send + 'static
where
    F: Fn(InteractionContext) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<()>> + Send + 'static,
{
    move |interaction: Interaction| {
        let context = rest.interaction(interaction.clone());
        let state = context.tracking_clone();
        let handler = handler(context);
        let error_reply = error_reply.clone();
        let catalog = catalog.clone();
        Box::pin(async move {
            match handler.await {
                Ok(()) => Ok(()),
                Err(error) => {
                    if interaction.kind != 4
                        && state.state() == ReplyState::Fresh
                        && let Some(content) =
                            error_reply.content(&error, &interaction, catalog.as_ref())
                    {
                        let mut response = state;
                        let _ = response.reply(&MessageBody::text(content), true).await;
                    }
                    Err(error)
                }
            }
        })
    }
}
