use micup::{
    Error,
    events::{self, EventMux},
    model::Patch,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use super::dispatch;

#[tokio::test]
async fn shared_subscriptions_observe_all_events_and_claim_once_across_dispatches() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mux = EventMux::default();
    let registry = mux.clone();
    let times = Arc::new(AtomicUsize::new(0));
    let once = times.clone();
    let id = registry.once_raw("SAMPLE", move |_| {
        let once = once.clone();
        async move {
            tokio::task::yield_now().await;
            once.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
    });
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_by_listener = seen.clone();
    let any = registry.on_any(move |event| {
        let seen = seen_by_listener.clone();
        async move {
            seen.lock().unwrap().push(event.name.clone());
            Ok(())
        }
    });
    let first = dispatch("SAMPLE", Value::Null);
    let (left, right) = tokio::join!(mux.handle(first.clone()), mux.handle(first));
    left.unwrap();
    right.unwrap();
    assert_eq!(times.load(Ordering::Relaxed), 1);
    assert!(!registry.remove(id));
    mux.handle(dispatch("FUTURE_EVENT", Value::Null))
        .await
        .unwrap();
    assert!(registry.remove(any));
    mux.handle(dispatch("HIDDEN", Value::Null)).await.unwrap();
    assert_eq!(*seen.lock().unwrap(), ["SAMPLE", "SAMPLE", "FUTURE_EVENT"]);
}

#[tokio::test]
async fn reports_timeout_and_propagates_errors_selected_for_replay() {
    use std::{future::pending, time::Duration};

    let delay = Duration::from_millis(1);
    let trace = Arc::new(Mutex::new(Vec::new()));
    let trace_for_error = trace.clone();
    let mut options = events::SafeHandlerOptions::default().on_error(move |error, event| {
        assert!(matches!(error, Error::TaskTimedOut));
        trace_for_error.lock().unwrap().push(event.sequence);
    });
    options.timeout = Some(delay);
    let mux = EventMux::default();
    mux.on_raw(
        "SLOW",
        events::safe_handler(|_| pending::<micup::Result<()>>(), options),
    );
    mux.on_raw(
        "REPLAY",
        events::safe_handler(
            |_| async { Err(Error::Gateway("replay")) },
            events::SafeHandlerOptions::default().retry_if(|_, _| true),
        ),
    );
    mux.handle(dispatch("SLOW", Value::Null)).await.unwrap();
    assert_eq!(*trace.lock().unwrap(), [Some(5)]);
    assert!(matches!(
        mux.handle(dispatch("REPLAY", Value::Null)).await,
        Err(Error::Gateway("replay"))
    ));
    assert!(matches!(
        events::background(pending(), Some(delay)).await.unwrap(),
        Err(Error::TaskTimedOut)
    ));
}

#[tokio::test]
async fn routes_typed_and_raw_handlers_in_order() {
    let mux = EventMux::default();
    let trace = Arc::new(Mutex::new(Vec::new()));
    let typed = trace.clone();
    mux.on(events::MESSAGE_UPDATE, move |message, event| {
        let typed = typed.clone();
        async move {
            assert_eq!(message.id, "10");
            assert!(message.author.is_none());
            assert_eq!(message.edited_timestamp, Patch::Clear);
            assert!(message.referenced_message.is_unset());
            assert_eq!(event.shard_id, 1);
            typed.lock().unwrap().push("typed");
            Ok(())
        }
    });
    let raw = trace.clone();
    let registration = mux.on_raw("MESSAGE_UPDATE", move |event| {
        let raw = raw.clone();
        async move {
            assert_eq!(event.data["channel_id"], "7");
            raw.lock().unwrap().push("raw");
            Ok(())
        }
    });
    let event = dispatch(
        "MESSAGE_UPDATE",
        json!({
            "id":"10", "channel_id":"7", "edited_timestamp":null
        }),
    );
    assert!(events::MESSAGE_CREATE.decode(&event).unwrap().is_none());
    mux.handle(event.clone()).await.unwrap();
    assert!(mux.remove(registration));
    mux.handle(event).await.unwrap();
    assert_eq!(*trace.lock().unwrap(), ["typed", "raw", "typed"]);
    assert!(matches!(
        mux.handle(dispatch("MESSAGE_UPDATE", json!({}))).await,
        Err(Error::Json(_))
    ));

    mux.on_raw("NEW_MICUP_EVENT", |event| async move {
        assert_eq!(event.data["value"], 42);
        Ok(())
    });
    mux.handle(dispatch("NEW_MICUP_EVENT", json!({"value":42})))
        .await
        .unwrap();
}
