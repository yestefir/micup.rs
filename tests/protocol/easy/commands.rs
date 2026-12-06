use crate::support::{discover, read_request, reply};
use micup::{
    easy::{Client, ClientOptions, CommandSync, CommandSyncOptions, Shards},
    model::{CommandDefinition, CommandOption, locale::MessageCatalog},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn reconciles_guild_commands_without_rewriting_unchanged_definitions() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/applications/@me http/1.1"));
            reply(socket, "200 OK", "", json!({"id":"11","name":"bot"})).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/applications/11/guilds/10/commands http/1.1"));
            reply(socket, "200 OK", "", json!([
                {"id":"21","application_id":"11","type":1,"name":"ping","description":"Ping","dm_permission":true,"options":[{"type":3,"name":"echo","description":"Value","required":false}]},
                {"id":"22","application_id":"11","type":1,"name":"clock","description":"Old clock","default_member_permissions":"8"},
                {"id":"23","application_id":"11","type":1,"name":"obsolete","description":"Remove it"}
            ])).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/applications/11/guilds/10/commands/22 http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["description"], "New clock");
            assert!(body["name_localizations"].as_object().is_none_or(|values| values.is_empty()));
            assert_eq!(body.get("default_member_permissions"), Some(&Value::Null));
            reply(socket, "200 OK", "", json!({"id":"22","application_id":"11","type":1,"name":"clock","description":"New clock"})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/applications/11/guilds/10/commands http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["name"], "notes");
            assert!(body["name_localizations"].as_object().is_none_or(|values| values.is_empty()));
            reply(socket, "200 OK", "", json!({"id":"24","application_id":"11","type":1,"name":"notes","description":"Notes"})).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("delete /api/v1/applications/11/guilds/10/commands/23 http/1.1"));
            reply(socket, "204 No Content", "", Value::Null).await;
        });

        let catalog = MessageCatalog::new(
            "en-US",
            BTreeMap::from([
                (
                    "en-US".into(),
                    BTreeMap::from([
                        ("clock.name".into(), "clock".into()),
                        ("notes.name".into(), "notes".into()),
                    ]),
                ),
                ("tr".into(), BTreeMap::from([
                    ("clock.name".into(), "saat".into()),
                    ("notes.name".into(), "notlar".into()),
                ])),
            ]),
        )
        .unwrap();
        let mut client = Client::connect_to(
            &format!("http://{addr}"),
            "test-token",
            ClientOptions {
                shards: Shards::Disabled,
                catalog: Some(catalog),
                localize_commands: false,
                ..ClientOptions::default()
            },
        )
        .await
        .unwrap();
        let mut ping = CommandDefinition::slash("ping", "Ping");
        ping.options.push(CommandOption::new(3, "echo", "Value"));
        client.define_command(ping).unwrap();
        client.define_command(CommandDefinition::slash("clock", "New clock")).unwrap();
        client.define_command(CommandDefinition::slash("notes", "Notes")).unwrap();
        assert_eq!(client.register_commands(&CommandSyncOptions { guild_id: Some("10".into()), prune: true, strict_localization: false }).await.unwrap(),
            CommandSync { created: vec!["notes".into()], updated: vec!["clock".into()], unchanged: vec!["ping".into()], deleted: vec!["obsolete".into()] });
        server.await.unwrap();
    }).await.unwrap();
}
