use super::{EventType, guarded_task};
use crate::{Error, Event, Result};
use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use std::{
    collections::HashMap,
    future::Future,
    sync::{Arc, Mutex},
};

type Callback = Box<dyn Fn(Arc<Event>) -> BoxFuture<'static, Result<()>> + Send + Sync>;

#[derive(Clone, Debug)]
pub struct HandlerId {
    name: Option<String>,
    id: Arc<()>,
}

struct Handler {
    id: HandlerId,
    once: bool,
    callback: Callback,
}

#[derive(Default)]
struct Registry {
    any: Vec<Arc<Handler>>,
    named: HashMap<String, Vec<Arc<Handler>>>,
}

/// Clones share subscriptions. Dispatch uses a snapshot and runs handlers in
/// registration order, with catch-all listeners first.
#[derive(Clone, Default)]
pub struct EventMux(Arc<Mutex<Registry>>);

impl EventMux {
    pub fn on<T, H, F>(&self, event_type: EventType<T>, handler: H) -> HandlerId
    where
        T: DeserializeOwned + 'static,
        H: Fn(T, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.on_raw(event_type.name(), typed_handler(handler))
    }

    pub fn once<T, H, F>(&self, event_type: EventType<T>, handler: H) -> HandlerId
    where
        T: DeserializeOwned + 'static,
        H: Fn(T, Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.once_raw(event_type.name(), typed_handler(handler))
    }

    pub fn on_raw<H, F>(&self, name: impl Into<String>, handler: H) -> HandlerId
    where
        H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.register(Some(name.into()), false, handler)
    }

    pub fn once_raw<H, F>(&self, name: impl Into<String>, handler: H) -> HandlerId
    where
        H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.register(Some(name.into()), true, handler)
    }

    pub fn on_any<H, F>(&self, handler: H) -> HandlerId
    where
        H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.register(None, false, handler)
    }

    pub fn once_any<H, F>(&self, handler: H) -> HandlerId
    where
        H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        self.register(None, true, handler)
    }

    fn register<H, F>(&self, name: Option<String>, once: bool, handler: H) -> HandlerId
    where
        H: Fn(Arc<Event>) -> F + Send + Sync + 'static,
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let id = HandlerId {
            name,
            id: Arc::new(()),
        };
        let callback = Arc::new(Handler {
            id: id.clone(),
            once,
            callback: Box::new(move |event| Box::pin(handler(event))),
        });
        let mut registry = self.0.lock().expect("event registry lock poisoned");
        match &id.name {
            Some(name) => registry
                .named
                .entry(name.clone())
                .or_default()
                .push(callback),
            None => registry.any.push(callback),
        }
        id
    }

    pub fn remove(&self, handler: HandlerId) -> bool {
        self.remove_by_id(&handler)
    }

    fn remove_by_id(&self, id: &HandlerId) -> bool {
        let mut registry = self.0.lock().expect("event registry lock poisoned");
        let handlers = match &id.name {
            Some(name) => registry.named.get_mut(name),
            None => Some(&mut registry.any),
        };
        let Some(handlers) = handlers else {
            return false;
        };
        let Some(index) = handlers
            .iter()
            .position(|handler| Arc::ptr_eq(&handler.id.id, &id.id))
        else {
            return false;
        };
        let removed = handlers.remove(index);
        if handlers.is_empty()
            && let Some(name) = &id.name
        {
            registry.named.remove(name);
        }
        drop(registry);
        drop(removed);
        true
    }

    /// Propagates the first error. A Gateway session may replay that event.
    pub async fn handle(&self, event: Event) -> Result<()> {
        self.dispatch(Arc::new(event), |error, _| Err(error)).await
    }

    /// Reports handler failures and continues to the remaining listeners.
    pub async fn handle_reporting(&self, event: Event, report: impl Fn(Error, &Event)) {
        let _ = self
            .dispatch(Arc::new(event), |error, event| {
                report(error, event);
                Ok(())
            })
            .await;
    }

    pub(crate) async fn dispatch(
        &self,
        event: Arc<Event>,
        on_error: impl Fn(Error, &Event) -> Result<()>,
    ) -> Result<()> {
        let handlers: Vec<_> = {
            let registry = self.0.lock().expect("event registry lock poisoned");
            registry
                .any
                .iter()
                .chain(registry.named.get(&event.name).into_iter().flatten())
                .cloned()
                .collect()
        };
        for handler in handlers {
            if handler.once && !self.remove_by_id(&handler.id) {
                continue;
            }
            if let Err(error) =
                guarded_task(async { (handler.callback)(event.clone()).await }, None).await
            {
                on_error(error, &event)?;
            }
        }
        Ok(())
    }
}

fn typed_handler<T, H, F>(
    handler: H,
) -> impl Fn(Arc<Event>) -> BoxFuture<'static, Result<()>> + Send + Sync
where
    T: DeserializeOwned + 'static,
    H: Fn(T, Arc<Event>) -> F + Send + Sync + 'static,
    F: Future<Output = Result<()>> + Send + 'static,
{
    move |event| {
        let future = event.decode().map(|payload| handler(payload, event));
        Box::pin(async move { future?.await })
    }
}
