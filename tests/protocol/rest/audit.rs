use crate::support::{discover, read_request, reply};
use futures_util::TryStreamExt;
use micup::{
    Error, Event, MicupClient, events,
    model::{audit_action, limits},
    rest::AuditLogQuery,
};
use serde_json::json;
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn audit_log_preserves_typed_metadata_and_filters_every_page() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10/audit-logs?after=1&action_type=65000&limit=1 http/1.1"));
            reply(socket, "200 OK", "", json!({
                "audit_log_entries":[{
                    "id":"70","action_type":65000,"target_id":"20","user_id":"9","reason":"review",
                    "options":{"channel_id":"21","message_id":"22","id":"20","type":"1","count":"9007199254740993",
                        "delete_message_seconds":30,"max_age":null,"max_uses":"0","inviter_id":"9",
                        "role_name":"Stage","temporary":true,"future_option":{"enabled":true}},
                    "changes":[{"key":"hoist","old_value":false,"new_value":true}]
                }],
                "webhooks":[{"id":"31","name":"Audit","avatar":"icon","future_webhook_field":7}],
                "users":null,"threads":null,"future_log_field":true
            })).await;

            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10/audit-logs?user_id=9&action_type=31&limit=100 http/1.1"));
            let page: Vec<_> = (103..203).rev().map(|id| json!({"id":id.to_string(),"action_type":audit_action::ROLE_UPDATE})).collect();
            assert_eq!(page.len(), usize::from(limits::AUDIT_LOG_ENTRIES));
            reply(socket, "200 OK", "", json!({"audit_log_entries":page})).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10/audit-logs?before=103&user_id=9&action_type=31&limit=100 http/1.1"));
            reply(socket, "200 OK", "", json!({"audit_log_entries":[{"id":"102","action_type":31,"changes":null}]})).await;
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
            assert!(matches!(client.rest.audit_log("10", AuditLogQuery {
                before: Some("300"), after: Some("300"), ..AuditLogQuery::default()
            }).await, Err(Error::Configuration(_))));
            let log = client.rest.audit_log("10", AuditLogQuery {
                after: Some("1"), action_type: Some(65_000), limit: Some(1), ..AuditLogQuery::default()
            }).await.unwrap();
            let entry = &log.entries[0];
            assert_eq!(entry.action_type, 65_000);
            let options = entry.options.as_ref().unwrap();
            assert_eq!(options.count, Some(9_007_199_254_740_993));
            assert_eq!(options.kind, Some(1));
            assert_eq!(options.delete_message_seconds, Some(30));
            assert_eq!(options.max_uses, Some(0));
            assert_eq!(options.temporary, Some(true));
            assert_eq!(options.role_name.as_deref(), Some("Stage"));
            assert_eq!(options.extra["future_option"]["enabled"], true);
            assert_eq!(entry.changes[0].new_value, true);
            assert_eq!(log.webhooks[0].avatar_hash.as_deref(), Some("icon"));
            assert_eq!(log.webhooks[0].extra["future_webhook_field"], 7);
            assert!(log.users.is_empty() && log.threads.is_empty());
            assert_eq!(log.extra["future_log_field"], true);

            let entries: Vec<_> = client.rest.iterate_audit_log("10", Some("9"), Some(audit_action::ROLE_UPDATE)).try_collect().await.unwrap();
            assert_eq!(entries.len(), 101);
            assert_eq!(entries.last().unwrap().id, "102");
            assert!(entries.last().unwrap().changes.is_empty());
        };
        tokio::join!(server, client);
    }).await.unwrap();
}

#[test]
fn gateway_audit_events_use_the_same_options_model() {
    let event = Event {
        name: "GUILD_AUDIT_LOG_ENTRY_CREATE".into(),
        data: json!({"id":"10","guild_id":"20","action_type":audit_action::MESSAGE_BULK_DELETE,
            "options":{"channel_id":"30","count":"12"},"extra_entry_field":[1,2]}),
        sequence: None,
        shard_id: 0,
    };
    let audit = events::GUILD_AUDIT_LOG_ENTRY_CREATE
        .decode(&event)
        .unwrap()
        .unwrap();
    assert_eq!(audit.guild_id, "20");
    assert_eq!(audit.entry.options.unwrap().count, Some(12));
    assert_eq!(audit.entry.extra["extra_entry_field"], json!([1, 2]));
}
