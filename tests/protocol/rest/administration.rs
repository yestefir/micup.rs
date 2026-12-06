use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::{MessageBody, Patch, PermissionOverwrite, Permissions},
    rest::{
        BanOptions, ChannelEdit, ForumPostInput, MemberEdit, MemberSettings, RoleEdit, RolePosition,
    },
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn administers_guild_members_and_roles_with_audit_reason_and_decimal_masks() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/guilds/10/roles http/1.1"));
            assert!(head.contains("x-audit-log-reason: new%20role\r\n"));
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({
                    "name":"Stage","permissions":"4611686018427387904"
                })
            );
            reply(
                socket,
                "200 OK",
                "",
                json!({"id":"11","name":"Stage","permissions":"4611686018427387904",
                    "colors":{"primary_color":1193046,"secondary_color":null,"tertiary_color":255},
                    "hoist":true,"hoist_position":2}),
            )
            .await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/guilds/10/members/12 http/1.1"));
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({
                    "nick":null,"roles":["11"]
                })
            );
            reply(
                socket,
                "200 OK",
                "",
                json!({"user":{"id":"12","username":"guest"},"roles":["11"]}),
            )
            .await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("put /api/v1/guilds/10/bans/12 http/1.1"));
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({"delete_message_seconds":60,"ban_duration_seconds":120})
            );
            reply(socket, "200 OK", "", Value::Null).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        assert!(matches!(
            client
                .rest
                .move_roles(
                    "10",
                    &[RolePosition {
                        id: "10".into(),
                        position: 1
                    }],
                    None
                )
                .await,
            Err(Error::Configuration(_))
        ));
        let role = client
            .rest
            .create_role(
                "10",
                &RoleEdit {
                    name: Some("Stage".into()),
                    permissions: Some(Permissions::MANAGE_ROOM_STAGE),
                    ..RoleEdit::default()
                },
                Some("new role"),
            )
            .await
            .unwrap();
        assert_eq!(role.permissions, Permissions::MANAGE_ROOM_STAGE);
        let colors = role.colors.unwrap();
        assert_eq!(colors.primary_color, 0x12_34_56);
        assert_eq!(colors.secondary_color, None);
        assert_eq!(colors.tertiary_color, Some(255));
        assert_eq!(role.hoist_position, Some(2));
        let member = client
            .rest
            .edit_member(
                "10",
                "12",
                &MemberEdit {
                    profile: MemberSettings {
                        nick: Patch::Clear,
                        ..MemberSettings::default()
                    },
                    roles: Some(vec![role.id]),
                },
                None,
            )
            .await
            .unwrap();
        assert_eq!(member.roles, ["11"]);
        client
            .rest
            .ban_member(
                "10",
                "12",
                &BanOptions {
                    delete_message_seconds: Some(60),
                    ban_duration_seconds: Some(120),
                    reason: None,
                },
                None,
            )
            .await
            .unwrap();
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn applies_channel_overwrites_and_parses_forum_starter_message() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/channels/30 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({"topic":null,"parent_id":null}));
            reply(socket, "200 OK", "", json!({"id":"30","guild_id":"10","type":15})).await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("put /api/v1/channels/30/permissions/11 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({"type":0,"allow":"1024","deny":"2048"}));
            reply(socket, "200 OK", "", Value::Null).await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/30/threads http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({
                "name":"Öneri","auto_archive_duration":1440,"applied_tags":["20"],"message":{"content":"Merhaba"}
            }));
            reply(socket, "200 OK", "", json!({"id":"31","type":11,"parent_id":"30","message":{
                "id":"32","channel_id":"31","author":{"id":"4","username":"bot"},"content":"Merhaba"
            }})).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let channel = client.rest.edit_channel("30", &ChannelEdit {
            topic: Patch::Clear, parent_id: Patch::Clear, ..ChannelEdit::default()
        }, None).await.unwrap();
        assert_eq!(channel.kind, Some(15));
        client.rest.set_channel_permission("30", &PermissionOverwrite {
            id: "11".into(), kind: 0, allow: Permissions::VIEW_CHANNEL, deny: Permissions::SEND_MESSAGES
        }, None).await.unwrap();
        let post = client.rest.create_forum_post("30", &ForumPostInput {
            name: "Öneri".into(), auto_archive_duration: Some(1440), rate_limit_per_user: None,
            applied_tags: Some(vec!["20".into()]), message: MessageBody::text("Merhaba")
        }, &[], None).await.unwrap();
        assert!(post.channel.is_thread());
        assert_eq!(post.message.unwrap().id, "32");
        server.await.unwrap();
    }).await.unwrap();
}
