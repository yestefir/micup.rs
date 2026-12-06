use micup::events::{self, EventMux};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

use super::dispatch;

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
