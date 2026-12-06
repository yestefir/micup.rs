use micup::Event;
use serde_json::Value;

#[path = "events/mux.rs"]
mod mux;
#[path = "events/payloads.rs"]
mod payloads;
#[path = "events/router.rs"]
mod router;
#[path = "events/tags.rs"]
mod tags;

fn dispatch(name: &str, data: Value) -> Event {
    Event {
        name: name.into(),
        data,
        sequence: Some(5),
        shard_id: 1,
    }
}
