use micup::events::EventMux;
use serde_json::json;
use std::sync::{Arc, Mutex};

use super::dispatch;

#[tokio::test]
async fn tracks_tag_changes_without_treating_missing_fields_as_clears() {
    let events = EventMux::default();
    let trace = Arc::new(Mutex::new(Vec::new()));
    let changes = trace.clone();
    let listener = events.on_guild_tag_change(move |change, _| {
        let changes = changes.clone();
        async move {
            changes.lock().unwrap().push(change);
            Ok(())
        }
    });
    for (name, data) in [
        (
            "GUILD_MEMBERS_CHUNK",
            json!({"members":[{"user":{"id":"8","tag_guild_id":"1"}}]}),
        ),
        ("USER_UPDATE", json!({"id":"8","username":"new"})),
        (
            "GUILD_MEMBER_UPDATE",
            json!({"guild_id":"2","user":{"id":"8","tag_guild_id":"2"}}),
        ),
        ("USER_UPDATE", json!({"id":"8","tag_guild_id":"2"})),
        ("USER_UPDATE", json!({"id":"8","tag_guild_id":null})),
    ] {
        events.handle(dispatch(name, data)).await.unwrap();
    }
    events.remove_guild_tag_listener(listener);
    events
        .handle(dispatch(
            "USER_UPDATE",
            json!({"id":"8","tag_guild_id":"3"}),
        ))
        .await
        .unwrap();
    let changes = trace.lock().unwrap();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].guild_id.as_deref(), Some("2"));
    assert_eq!(changes[0].previous.as_deref(), Some("1"));
    assert_eq!(changes[0].current.as_deref(), Some("2"));
    assert_eq!(changes[1].previous.as_deref(), Some("2"));
    assert!(changes[1].cleared());
}
