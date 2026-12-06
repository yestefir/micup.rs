use micup::{
    Error, Event,
    events::{self, EventMux},
    model::{Interaction, MessageNonce, Patch, constants},
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

fn dispatch(name: &str, data: Value) -> Event {
    Event {
        name: name.into(),
        data,
        sequence: Some(5),
        shard_id: 1,
    }
}

#[test]
fn message_update_exposes_forwarded_content_and_nullable_call_metadata() {
    let event = dispatch(
        "MESSAGE_UPDATE",
        json!({
            "id":"20","channel_id":"30","nonce":"sample","call":null,
            "message_reference":{"type":1,"message_id":"40","attachment_ids":[]},
            "message_snapshots":[{"message":{"content":"snapshot","attachments":null}}],
            "users":[{"id":"12","username":"author"}],
            "future_key":true
        }),
    );
    let update = events::MESSAGE_UPDATE.decode(&event).unwrap().unwrap();
    assert!(matches!(update.nonce, Some(MessageNonce::Text(nonce)) if nonce == "sample"));
    assert!(matches!(update.call, Patch::Clear));
    let Patch::Set(reference) = update.message_reference else {
        panic!("expected message reference")
    };
    assert_eq!(reference.message_id.as_deref(), Some("40"));
    assert_eq!(reference.attachment_ids, Some(vec![]));
    let snapshots = update.message_snapshots.unwrap();
    assert_eq!(snapshots[0].message.content, "snapshot");
    assert!(snapshots[0].message.attachments.is_empty());
    assert_eq!(update.users.unwrap()[0].id, "12");
    assert_eq!(update.extra["future_key"], true);

    let event = dispatch(
        "MESSAGE_UPDATE",
        json!({
            "id":"20","channel_id":"30","call":{"participants":["12","13"],"ended_timestamp":null}
        }),
    );
    let update = events::MESSAGE_UPDATE.decode(&event).unwrap().unwrap();
    let Patch::Set(call) = update.call else {
        panic!("expected call metadata")
    };
    assert_eq!(call.participants, ["12", "13"]);
    assert!(call.ended_timestamp.is_none());
    assert!(update.message_reference.is_unset());
}

#[test]
fn interaction_model_keeps_all_sdk_context_fields_and_unknown_properties() {
    let interaction: Interaction = serde_json::from_value(json!({
        "id":"1","application_id":"2","type":3,"version":1,"token":"secret",
        "guild_id":"10","channel_id":"20","context":0,"attachment_size_limit":8388608,
        "authorizing_integration_owners":{"0":"10"},
        "data":{"id":"40","name":"hello","guild_id":"10","type":1,"future_data":7,
            "options":[{"name":"value","type":3,"value":"ok","future_option":true}]},
        "guild":{"id":"10","locale":"tr","features":["VERIFIED"],"future":true},
        "future_interaction_field":"kept"
    }))
    .unwrap();
    assert_eq!(interaction.version, Some(1));
    assert_eq!(
        interaction.context,
        Some(constants::interaction_context::GUILD)
    );
    assert_eq!(interaction.attachment_size_limit, Some(8_388_608));
    let data = interaction.data.as_ref().unwrap();
    assert_eq!(data.guild_id.as_deref(), Some("10"));
    assert_eq!(data.extra["future_data"], 7);
    assert_eq!(data.options[0].extra["future_option"], true);
    assert_eq!(
        interaction.authorizing_integration_owners.unwrap()["0"],
        "10"
    );
    let guild = interaction.guild.unwrap();
    assert_eq!(guild.locale.as_deref(), Some("tr"));
    assert_eq!(guild.features, ["VERIFIED"]);
    assert_eq!(guild.extra["future"], true);
    assert_eq!(interaction.extra["future_interaction_field"], "kept");
    let resolved: Interaction = serde_json::from_value(json!({
        "id":"5","application_id":"2","type":2,"token":"secret",
        "data":{"id":"6","name":"inspect","type":1,"resolved":{"attachments":{
            "7":{"id":"7","filename":"report.txt","url":"https://cdn.example/report.txt","size":12,"future_attachment":true}
        }}}
    }))
    .unwrap();
    let attachment = &resolved.data.unwrap().resolved.unwrap().attachments["7"];
    assert_eq!(attachment.filename, "report.txt");
    assert_eq!(
        attachment.url.as_deref(),
        Some("https://cdn.example/report.txt")
    );
    assert_eq!(attachment.extra["future_attachment"], true);

    let partial_guild: Interaction = serde_json::from_value(json!({
        "id":"3","application_id":"2","type":2,"token":"secret",
        "guild":{"id":"10"}
    }))
    .unwrap();
    assert!(partial_guild.guild.unwrap().features.is_empty());

    assert_eq!(constants::interaction_type::MODAL, 5);
    assert_eq!(constants::command_type::MESSAGE, 3);
    assert_eq!(constants::command_option_type::ATTACHMENT, 11);
    assert_eq!(constants::component_type::CHANNEL_SELECT, 8);
}

#[test]
fn thread_delete_has_the_dedicated_payload_used_by_the_other_sdks() {
    let event = dispatch(
        "THREAD_DELETE",
        json!({"id":"30","guild_id":"10","parent_id":"20","type":11}),
    );
    let deleted = events::THREAD_DELETE.decode(&event).unwrap().unwrap();
    assert_eq!(deleted.id, "30");
    assert_eq!(deleted.guild_id, "10");
    assert_eq!(deleted.parent_id.as_deref(), Some("20"));
    assert_eq!(deleted.kind, 11);
}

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

#[test]
fn decodes_nested_guilds_and_presence_with_partial_users() {
    let event = dispatch(
        "GUILD_SYNC",
        json!({
            "guild_id":"8", "properties":{"name":"Sample","owner_id":"7"},
            "channels":[{"id":"10","type":2}], "members":null,
            "presences":[{"user":{"id":"7","username":"sample","bio":"hello","mention_flags":5,"future_user_field":true},"status":"idle"}]
        }),
    );
    let data = events::GUILD_SYNC.decode(&event).unwrap().unwrap();
    assert_eq!(data.guild.id, "8");
    assert_eq!(data.guild.name.as_deref(), Some("Sample"));
    assert_eq!(data.channels[0].kind, Some(2));
    assert!(data.members.is_empty());
    assert_eq!(data.presences[0].user.id, "7");
    assert_eq!(data.presences[0].user.username.as_deref(), Some("sample"));
    assert_eq!(data.presences[0].user.bio.as_deref(), Some("hello"));
    assert_eq!(data.presences[0].user.mention_flags, Some(5));
    assert_eq!(data.presences[0].user.extra["future_user_field"], true);

    let raw = dispatch(
        "VOICE_SERVER_UPDATE",
        json!({
            "guild_id":"8","connection_id":"test","token":"voice-secret","e2ee_key":"voice-key"
        }),
    );
    let voice = events::VOICE_SERVER_UPDATE.decode(&raw).unwrap().unwrap();
    assert_eq!(voice.token.as_deref(), Some("voice-secret"));
    assert!(!format!("{voice:?}").contains("voice-secret"));
    assert!(!format!("{voice:?}").contains("voice-key"));
}

#[tokio::test]
async fn routes_interactions_by_kind_path_and_longest_prefix() {
    let mut router = events::InteractionRouter::default();
    let selected = Arc::new(Mutex::new(Vec::new()));
    let command_log = selected.clone();
    router
        .command("admin config set", move |interaction| {
            let command_log = command_log.clone();
            async move {
                let data = interaction.command_data().unwrap();
                assert_eq!(data.option("key").unwrap().as_str(), Some("welcome"));
                assert_eq!(interaction.invoker().unwrap().id, "3");
                command_log.lock().unwrap().push("command");
                Ok(())
            }
        })
        .unwrap();
    let autocomplete_log = selected.clone();
    router
        .autocomplete("admin *", move |interaction| {
            let autocomplete_log = autocomplete_log.clone();
            async move {
                assert_eq!(
                    interaction
                        .command_data()
                        .unwrap()
                        .focused_option()
                        .unwrap()
                        .name,
                    "key"
                );
                autocomplete_log.lock().unwrap().push("autocomplete");
                Ok(())
            }
        })
        .unwrap();
    for (key, label) in [
        ("panel:*", "generic"),
        ("panel:role:*", "role"),
        ("panel:role:1", "exact"),
    ] {
        let selected = selected.clone();
        router
            .component(key, move |_| {
                let selected = selected.clone();
                async move {
                    selected.lock().unwrap().push(label);
                    Ok(())
                }
            })
            .unwrap();
    }
    let modal_log = selected.clone();
    router
        .modal("feedback", move |interaction| {
            let modal_log = modal_log.clone();
            async move {
                assert_eq!(interaction.data.unwrap().modal_field("text"), Some(""));
                modal_log.lock().unwrap().push("modal");
                Ok(())
            }
        })
        .unwrap();

    let mux = EventMux::default();
    mux.route_interactions(router);
    let event = |kind, data: Value| {
        dispatch(
            "INTERACTION_CREATE",
            json!({
                "id":"1", "application_id":"2", "token":"sample", "type":kind,"data":data,
                "user":{"id":"3","username":"sample"}
            }),
        )
    };
    let command = json!({"name":"admin","options":[{"name":"config","type":2,"options":[{
        "name":"set","type":1,"options":[{"name":"key","type":3,"value":"welcome","focused":true}]
    }]}]});
    mux.handle(event(2, command.clone())).await.unwrap();
    mux.handle(event(4, command)).await.unwrap();
    for id in ["panel:role:1", "panel:role:2", "panel:status", "no-match"] {
        mux.handle(event(3, json!({"custom_id":id}))).await.unwrap();
    }
    mux.handle(event(5, json!({"custom_id":"feedback","components":[{"components":[{"custom_id":"text","value":""}]}]}))).await.unwrap();
    assert_eq!(
        *selected.lock().unwrap(),
        [
            "command",
            "autocomplete",
            "exact",
            "role",
            "generic",
            "modal"
        ]
    );
}
