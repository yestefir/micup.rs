use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    interaction::ReplyState,
    model::{
        CommandDefinition, CommandEdit, CommandOption, Interaction, MessageBody, Modal, Patch,
    },
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn tracks_deferred_reply_and_manages_follow_up() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/14/token/callback http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"type":5,"data":{"flags":64}}));
            reply(socket, "204 No Content", "", Value::Null).await;

            for (request, id, content, flags) in [
                ("patch /api/v1/webhooks/12/token/messages/@original http/1.1", "20", "done", None),
                ("post /api/v1/webhooks/12/token http/1.1", "21", "details", Some(68)),
                ("patch /api/v1/webhooks/12/token/messages/21 http/1.1", "21", "corrected", None),
            ] {
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with(request));
                let data: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(data["content"], content);
                assert_eq!(data.get("flags").and_then(Value::as_u64), flags);
                reply(socket, "200 OK", "", json!({
                    "id":id,"channel_id":"10","author":{"id":"12","username":"bot"},"content":content
                })).await;
            }

            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("delete /api/v1/webhooks/12/token/messages/21 http/1.1"));
            reply(socket, "204 No Content", "", Value::Null).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let interaction = serde_json::from_value(json!({"id":"14","application_id":"12","token":"token","type":2})).unwrap();
        let mut context = client.rest.interaction(interaction);
        assert!(matches!(context.fetch_reply().await, Err(Error::InteractionUnanswered)));
        context.defer_reply(true).await.unwrap();
        assert_eq!(context.state(), ReplyState::Deferred);
        assert!(matches!(context.defer_reply(false).await, Err(Error::InteractionAlreadyAcknowledged)));
        let original = context.edit_reply(&MessageBody::text("done"), &[]).await.unwrap();
        assert_eq!(original.id, "20");
        assert_eq!(context.state(), ReplyState::Replied);
        let follow_up = context.follow_up(&MessageBody { flags: Some(4), ..MessageBody::text("details") }, &[], true).await.unwrap();
        let edited = client.rest.edit_follow_up(context.raw(), &follow_up.id, &MessageBody::text("corrected"), &[]).await.unwrap();
        assert_eq!(edited.content, "corrected");
        client.rest.delete_follow_up(context.raw(), &follow_up.id).await.unwrap();
        server.await.unwrap();
    }).await.unwrap();
}

#[tokio::test]
async fn registers_guild_command_and_posts_interaction_callback() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server =
            tokio::spawn(async move {
                discover(
                    &listener,
                    &format!("http://{addr}/api"),
                    &format!("ws://{addr}/gateway"),
                )
                .await;
                let (socket, head, body) = read_request(&listener).await;
                assert!(
                    head.starts_with("post /api/v1/applications/12/guilds/10/commands http/1.1")
                );
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "type": 1, "name": "ping", "description": "Ping the bot"
                    })
                );
                reply(socket, "200 OK", "", json!({
                "id": "13", "application_id": "12", "guild_id": "10", "name": "ping", "type": 1
            })).await;

                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with(
                    "post /api/v1/interactions/14/token%2fwith%3fdelimiters/callback http/1.1"
                ));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({
                        "type": 4, "data": {"content": "pong"}
                    })
                );
                reply(socket, "200 OK", "", json!({"ok": true})).await;
            });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let command = client
            .rest
            .create_command(
                "12",
                Some("10"),
                &CommandDefinition::slash("ping", "Ping the bot"),
            )
            .await
            .unwrap();
        assert_eq!(command.id, "13");
        let interaction: Interaction = serde_json::from_value(json!({
            "id": "14", "application_id": "12", "token": "token/with?delimiters",
            "type": 2, "data": {"name": "ping"}
        }))
        .unwrap();
        client
            .rest
            .respond(&interaction, &MessageBody::text("pong"))
            .await
            .unwrap();
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn validates_command_edits_and_modal_callbacks() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/applications/12/commands/13 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
                "options":[], "default_member_permissions":null
            }));
            reply(socket, "200 OK", "", json!({"id":"13","application_id":"12","name":"ölç","type":1})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/14/token/callback http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"type":9,"data":{
                "title":"Feedback","custom_id":"feedback","components":[{"type":1,"components":[]}]
            }}));
            reply(socket, "200 OK", "", Value::Null).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let mut invalid = CommandDefinition::slash("ölç", "test");
        invalid.options.push(CommandOption::new(3, "isteğe-bağlı", "optional"));
        let mut required = CommandOption::new(3, "zorunlu", "required");
        required.required = Some(true);
        invalid.options.push(required);
        assert!(matches!(client.rest.create_command("12", None, &invalid).await, Err(Error::Configuration(_))));
        let edit = CommandEdit { options: Some(Vec::new()), default_member_permissions: Patch::Clear, ..CommandEdit::default() };
        let updated = client.rest.edit_command("12", None, "13", &edit).await.unwrap();
        assert_eq!(updated.name, "ölç");

        let interaction: Interaction = serde_json::from_value(json!({
            "id":"14","application_id":"12","token":"token","type":2,"data":{"name":"ölç"}
        })).unwrap();
        let modal = Modal {
            title: "Feedback".into(), custom_id: "feedback".into(), components: vec![json!({"type":1,"components":[]})],
        };
        client.rest.show_modal(&interaction, &modal).await.unwrap();
        server.await.unwrap();
    }).await.unwrap();
}
