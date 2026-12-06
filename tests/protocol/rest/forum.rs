use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::{
        AttachmentReference, ForumEmoji, ForumTag, MessageBody, MessageReference, Patch,
        auto_archive_duration, channel_type, forum_layout, forum_sort_order, forum_tag_match,
        limits,
    },
    rest::{ChannelEdit, ForumPostInput, ThreadSearch},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn forum_settings_can_be_set_cleared_and_used_to_search_threads() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/channels/30 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({
                "default_auto_archive_duration":4320,"default_thread_rate_limit_per_user":null,
                "default_forum_layout":2,"default_tag_setting":"match_all","default_sort_order":1,
                "nsfw_override":null,"available_tags":[],"default_reaction_emoji":null
            }));
            reply(socket, "200 OK", "", json!({
                "id":"30","type":15,"default_auto_archive_duration":4320,
                "default_forum_layout":2,"default_tag_setting":"match_all","default_sort_order":1
            })).await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/channels/30 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({
                "default_auto_archive_duration":null,"default_forum_layout":null,"default_tag_setting":null
            }));
            reply(socket, "200 OK", "", json!({"id":"30","type":15,"default_forum_layout":null})).await;

            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/30/threads/search?name=build+check&tag_setting=match_all&archived=false&limit=25&tag=7&tag=8 http/1.1"));
            reply(socket, "200 OK", "", json!({"threads":[{"id":"32","type":11}],"members":null,"first_messages":null})).await;

            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/30/threads http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({
                "name":"Attachment only","auto_archive_duration":10080,"applied_tags":["7"],
                "message":{"attachments":[{"id":"60"}]}
            }));
            reply(socket, "200 OK", "", json!({"id":"32","parent_id":"30","type":11,
                "message":{"id":"39","channel_id":"32","author":{"id":"6","username":"bot"},
                    "attachments":[{"id":"60","filename":"report.pdf"}]}
            })).await;
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
            let tag = ForumTag { id: None, name: "bug".into(), moderated: false, emoji: ForumEmoji::default() };
            assert!(matches!(client.rest.edit_channel("30", &ChannelEdit {
                available_tags: Some(vec![tag.clone(), tag]), ..ChannelEdit::default()
            }, None).await, Err(Error::Configuration(_))));
            assert!(matches!(client.rest.edit_channel("30", &ChannelEdit {
                default_auto_archive_duration: Patch::Set(61), ..ChannelEdit::default()
            }, None).await, Err(Error::Configuration(_))));

            let channel = client.rest.edit_channel("30", &ChannelEdit {
                default_auto_archive_duration: Patch::Set(auto_archive_duration::THREE_DAYS),
                default_thread_rate_limit_per_user: Patch::Clear,
                default_forum_layout: Patch::Set(forum_layout::GRID),
                default_tag_setting: Patch::Set(forum_tag_match::ALL.into()),
                default_sort_order: Patch::Set(forum_sort_order::CREATION_TIME),
                nsfw_override: Patch::Clear,
                available_tags: Some(vec![]),
                default_reaction_emoji: Patch::Clear,
                ..ChannelEdit::default()
            }, None).await.unwrap();
            assert_eq!(channel.kind, Some(channel_type::GUILD_FORUM));
            assert_eq!(channel.default_forum_layout, Some(forum_layout::GRID));
            assert_eq!(channel.default_tag_setting.as_deref(), Some(forum_tag_match::ALL));

            let channel = client.rest.edit_channel("30", &ChannelEdit {
                default_auto_archive_duration: Patch::Clear,
                default_forum_layout: Patch::Clear,
                default_tag_setting: Patch::Clear,
                ..ChannelEdit::default()
            }, None).await.unwrap();
            assert!(channel.default_forum_layout.is_none());

            let threads = client.rest.search_threads("30", &ThreadSearch {
                name: Some("build check"), tags: &["7", "8"], tag_setting: Some(forum_tag_match::ALL),
                archived: Some(false), limit: Some(limits::THREAD_SEARCH_RESULTS), ..ThreadSearch::default()
            }).await.unwrap();
            assert!(threads.threads[0].is_thread());
            assert!(threads.members.is_empty() && threads.first_messages.is_empty());

            let mut input = ForumPostInput {
                name: "Attachment only".into(), auto_archive_duration: Some(auto_archive_duration::WEEK),
                rate_limit_per_user: None, applied_tags: Some(vec!["7".into()]),
                message: MessageBody { attachments: Some(vec![AttachmentReference {
                    id: "60".into(), filename: None, description: None,
                }]), ..MessageBody::default() },
            };
            input.message.tts = Some(true);
            assert!(matches!(client.rest.create_forum_post("30", &input, &[], None).await, Err(Error::Configuration(_))));
            input.message.tts = None;
            input.message.message_reference = Some(MessageReference { message_id:"39".into(), channel_id:"32".into() });
            assert!(matches!(client.rest.create_forum_post("30", &input, &[], None).await, Err(Error::Configuration(_))));
            input.message.message_reference = None;
            let post = client.rest.create_forum_post("30", &input, &[], None).await.unwrap();
            assert_eq!(post.channel.id, "32");
            assert_eq!(post.message.unwrap().attachments[0].id, "60");
        };
        tokio::join!(server, client);
    }).await.unwrap();
}
