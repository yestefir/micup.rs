use super::{EventMux, HandlerId, INTERACTION_CREATE};
use crate::{Error, Result, model::Interaction};
use futures_util::future::BoxFuture;
use std::{borrow::Cow, collections::HashMap, future::Future, sync::Arc};

type Handler = Box<dyn Fn(Interaction) -> BoxFuture<'static, Result<()>> + Send + Sync>;
type Routes = HashMap<String, Handler>;

/// Routes commands and autocomplete by command path, and components and modals by custom ID.
#[derive(Default)]
pub struct InteractionRouter {
    commands: Routes,
    autocomplete: Routes,
    components: Routes,
    modals: Routes,
}

impl InteractionRouter {
    pub fn command<H, F>(&mut self, path: &str, handler: H) -> Result<()>
    where
        H: Fn(Interaction) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        register(&mut self.commands, path, handler)
    }

    pub fn autocomplete<H, F>(&mut self, path: &str, handler: H) -> Result<()>
    where
        H: Fn(Interaction) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        register(&mut self.autocomplete, path, handler)
    }

    pub fn component<H, F>(&mut self, custom_id: &str, handler: H) -> Result<()>
    where
        H: Fn(Interaction) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        register(&mut self.components, custom_id, handler)
    }

    pub fn modal<H, F>(&mut self, custom_id: &str, handler: H) -> Result<()>
    where
        H: Fn(Interaction) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        register(&mut self.modals, custom_id, handler)
    }

    /// Exact keys take precedence. A trailing `*` matches by prefix, longest first.
    /// Returns `false` when no handler matches.
    pub async fn handle(&self, interaction: Interaction) -> Result<bool> {
        let Some(handler) = self.lookup(&interaction) else {
            return Ok(false);
        };
        handler(interaction).await?;
        Ok(true)
    }

    fn lookup(&self, interaction: &Interaction) -> Option<&Handler> {
        let (routes, key) = match interaction.kind {
            2 => (
                &self.commands,
                Cow::Owned(interaction.command_data()?.command_path().join(" ")),
            ),
            4 => (
                &self.autocomplete,
                Cow::Owned(interaction.command_data()?.command_path().join(" ")),
            ),
            3 => (&self.components, Cow::Borrowed(interaction.custom_id()?)),
            5 => (&self.modals, Cow::Borrowed(interaction.custom_id()?)),
            _ => return None,
        };
        routes.get(key.as_ref()).or_else(|| {
            routes
                .iter()
                .filter_map(|(candidate, handler)| {
                    let prefix = candidate.strip_suffix('*')?;
                    key.starts_with(prefix).then_some((prefix.len(), handler))
                })
                .max_by_key(|&(length, _)| length)
                .map(|(_, handler)| handler)
        })
    }
}

impl EventMux {
    /// Runs the router on `INTERACTION_CREATE`. Unmatched interactions are ignored.
    pub fn route_interactions(&self, router: InteractionRouter) -> HandlerId {
        let router = Arc::new(router);
        self.on(INTERACTION_CREATE, move |interaction, _event| {
            let router = router.clone();
            async move { router.handle(interaction).await.map(|_| ()) }
        })
    }
}

fn register<H, F>(routes: &mut Routes, key: &str, handler: H) -> Result<()>
where
    H: Fn(Interaction) -> F + Send + Sync + 'static,
    F: Future<Output = Result<()>> + Send + 'static,
{
    if key.is_empty() {
        return Err(Error::Configuration(
            "a Micup interaction route is required",
        ));
    }
    routes.insert(
        key.to_owned(),
        Box::new(move |interaction| Box::pin(handler(interaction))),
    );
    Ok(())
}
