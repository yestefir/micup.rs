use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::Patch,
    rest::{RoleCreate, RoleEdit},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn copies_a_role_icon_and_updates_or_clears_its_hoist_position() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/guilds/10/roles http/1.1"));
            assert!(head.contains("x-audit-log-reason: copy%20icon\r\n"));
            assert_eq!(
                serde_json::from_slice::<Value>(&bytes).unwrap(),
                json!({
                    "name":"Copy","color":0,"icon_source_role_id":"11"
                })
            );
            reply(
                socket,
                "200 OK",
                "",
                json!({"id":"12","name":"Copy","icon":"icon-hash"}),
            )
            .await;
            for (position, icon_fields) in [
                (
                    json!(0),
                    json!({"hoist_position":0,"icon":null,"unicode_emoji":"🦀"}),
                ),
                (Value::Null, json!({"hoist_position":null})),
            ] {
                let (socket, head, bytes) = read_request(&listener).await;
                assert!(head.starts_with("patch /api/v1/guilds/10/roles/12 http/1.1"));
                assert_eq!(
                    serde_json::from_slice::<Value>(&bytes).unwrap(),
                    icon_fields
                );
                reply(
                    socket,
                    "200 OK",
                    "",
                    json!({"id":"12","hoist_position":position}),
                )
                .await;
            }
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let settings = RoleEdit {
                name: Some("Copy".into()),
                color: Some(0),
                ..RoleEdit::default()
            };
            let conflicting_icons = RoleEdit {
                icon: Patch::Set("new-image".into()),
                unicode_emoji: Patch::Set("🦀".into()),
                ..RoleEdit::default()
            };
            assert!(matches!(
                client
                    .rest
                    .create_role_with_options(
                        "10",
                        &RoleCreate {
                            settings: &settings,
                            icon_source_role_id: Some("role-alias"),
                        },
                        None
                    )
                    .await,
                Err(Error::Configuration(_))
            ));
            assert!(matches!(
                client
                    .rest
                    .edit_role("10", "12", &RoleEdit::default(), None)
                    .await,
                Err(Error::Configuration(_))
            ));
            assert!(matches!(
                client
                    .rest
                    .edit_role("10", "12", &conflicting_icons, None)
                    .await,
                Err(Error::Configuration(_))
            ));
            assert!(matches!(
                client.rest.delete_role("10", "10", None).await,
                Err(Error::Configuration(_))
            ));

            let role = client
                .rest
                .create_role_with_options(
                    "10",
                    &RoleCreate {
                        settings: &settings,
                        icon_source_role_id: Some("11"),
                    },
                    Some("copy icon"),
                )
                .await
                .unwrap();
            assert_eq!(role.icon.as_deref(), Some("icon-hash"));
            let role = client
                .rest
                .edit_role(
                    "10",
                    &role.id,
                    &RoleEdit {
                        hoist_position: Patch::Set(0),
                        icon: Patch::Clear,
                        unicode_emoji: Patch::Set("🦀".into()),
                        ..RoleEdit::default()
                    },
                    None,
                )
                .await
                .unwrap();
            assert_eq!(role.hoist_position, Some(0));
            let role = client
                .rest
                .edit_role(
                    "10",
                    &role.id,
                    &RoleEdit {
                        hoist_position: Patch::Clear,
                        ..RoleEdit::default()
                    },
                    None,
                )
                .await
                .unwrap();
            assert!(role.hoist_position.is_none());
        };
        tokio::join!(server, client);
    })
    .await
    .unwrap();
}
