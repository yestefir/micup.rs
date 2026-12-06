//! Typed payloads and handlers for Micup Gateway dispatches.

mod catalog;
mod chat;
mod guild;
mod guild_tag;
mod mux;
mod router;
mod social;
mod system;
mod tasks;

pub use catalog::*;
pub use chat::*;
pub use guild::*;
pub use guild_tag::{GuildTagChange, GuildTagListener};
pub use mux::{EventMux, HandlerId};
pub use router::InteractionRouter;
pub use social::*;
pub use system::*;
pub(crate) use tasks::guarded_task;
pub use tasks::{SafeHandlerOptions, background, safe_handler};

use crate::{Event, Result};
use serde::de::DeserializeOwned;
use std::{fmt, marker::PhantomData};

/// A dispatch name paired with its payload type.
pub struct EventType<T> {
    name: &'static str,
    payload: PhantomData<fn() -> T>,
}

impl<T> EventType<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            payload: PhantomData,
        }
    }

    pub const fn name(self) -> &'static str {
        self.name
    }
}

impl<T: DeserializeOwned> EventType<T> {
    /// Returns `None` when the dispatch has a different name.
    pub fn decode(self, event: &Event) -> Result<Option<T>> {
        if self.name == event.name {
            return event.decode().map(Some);
        }
        Ok(None)
    }
}

impl<T> Copy for EventType<T> {}

impl<T> Clone for EventType<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> fmt::Debug for EventType<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("EventType").field(&self.name).finish()
    }
}
