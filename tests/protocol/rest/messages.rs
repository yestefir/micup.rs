use crate::support::{discover, read_request, reply};
use futures_util::TryStreamExt;
use micup::{
    Error, MicupClient,
    model::{
        AllowedMentions, MessageBody, MessageNonce,
        embeds::{EmbedBuilder, attachment_url},
        message_reference_type,
    },
    rest::{MessageCursor, MessageForward, error_codes},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn send_dm_preserves_new_conversation_quota_error_without_long_retry() {
    timeout(Duration::from_secs(3), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/users/@me/channels http/1.1"));
            reply(
                socket,
                "429 Too Many Requests",
                "retry-after: 60\r\n",
                json!({"code":"NEW_DM_RATE_LIMITED","retry_after":60}),
            )
            .await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let error = client
            .rest
            .send_dm("10", &MessageBody::text("hello"))
            .await
            .unwrap_err();
        let Error::Api(api) = error else {
            panic!("expected API error");
        };
        assert_eq!(api.code.as_deref(), Some(error_codes::NEW_DM_RATE_LIMITED));
        assert!(api.is_rate_limited());
        assert_eq!(api.retry_after, Some(Duration::from_secs(60)));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn send_dm_preserves_spam_block_without_retrying_the_message() {
    timeout(Duration::from_secs(3), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/users/@me/channels http/1.1"));
            reply(socket, "200 OK", "", json!({"id":"20","type":1})).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/20/messages http/1.1"));
            reply(
                socket,
                "400 Bad Request",
                "",
                json!({"code":"SPAM_BLOCKED","message":"blocked"}),
            )
            .await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let error = client
            .rest
            .send_dm("10", &MessageBody::text("hello"))
            .await
            .unwrap_err();
        let Error::Api(api) = error else {
            panic!("expected API error");
        };
        assert_eq!(api.status.as_u16(), 400);
        assert_eq!(api.code.as_deref(), Some(error_codes::SPAM_BLOCKED));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn forwards_selected_content_and_decodes_wrapped_and_flat_snapshots() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, bytes) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
            let reference = json!({
                "type":1,"message_id":"20","channel_id":"30","guild_id":"40",
                "attachment_ids":["70"],"embed_indices":[]
            });
            assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), json!({"message_reference":reference}));
            reply(socket, "200 OK", "", json!({
                "id":"80","channel_id":"10","author":{"id":"11","username":"bot"},
                "nonce":9_007_199_254_740_993u64,"message_reference":reference,
                "message_snapshots":[
                    {"message":{
                        "content":"forwarded","mentions":["12"],"mention_channels":[{"id":"31","name":"news","type":5}],
                        "attachments":[{"id":"70","filename":"voice.ogg","duration":1.75,"expired":true,
                            "url":null,"waveform":"AAA","content_hash":"sample","placeholder":"preview"}],
                        "embeds":[{"title":"Original embed"}],"stickers":[{"id":"77","name":"sample"}],
                        "future_snapshot_key":"kept"
                    },"future_envelope_key":true},
                    {"content":"flat","attachments":[{"id":"71","filename":"preview.png","url":"https://media.example/preview.png"}]}
                ]
            })).await;
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
            let message = client.rest.forward_message("10", &MessageForward {
                channel_id:"30".into(), message_id:"20".into(), guild_id:Some("40".into()),
                attachment_ids:Some(vec!["70".into()]), embed_indices:Some(vec![]),
            }).await.unwrap();
            assert!(message.is_forwarded());
            let reference = message.message_reference.unwrap();
            assert_eq!(reference.kind, Some(message_reference_type::FORWARD));
            assert_eq!(reference.guild_id.as_deref(), Some("40"));
            assert_eq!(reference.attachment_ids.as_deref().unwrap(), ["70"]);
            assert_eq!(reference.embed_indices, Some(vec![]));
            let Some(MessageNonce::Number(nonce)) = message.nonce else { panic!("expected numeric nonce") };
            assert_eq!(nonce.as_u64(), Some(9_007_199_254_740_993));
            let [wrapped, flat] = message.message_snapshots.as_slice() else { panic!("expected two snapshots") };
            assert_eq!(wrapped.extra["future_envelope_key"], true);
            assert_eq!(wrapped.message.extra["future_snapshot_key"], "kept");
            assert_eq!(wrapped.message.content, "forwarded");
            assert_eq!(wrapped.message.mentions, ["12"]);
            assert_eq!(wrapped.message.mention_channels[0].kind, Some(5));
            assert_eq!(wrapped.message.stickers[0].id, "77");
            assert_eq!(wrapped.message.embeds[0].title.as_deref(), Some("Original embed"));
            let attachment = &wrapped.message.attachments[0];
            assert!(attachment.url.is_none());
            assert_eq!(attachment.duration, Some(1.75));
            assert_eq!(attachment.expired, Some(true));
            assert_eq!(attachment.waveform.as_deref(), Some("AAA"));
            assert_eq!(attachment.content_hash.as_deref(), Some("sample"));
            assert_eq!(attachment.placeholder.as_deref(), Some("preview"));
            assert_eq!(flat.message.content, "flat");
            assert_eq!(flat.message.attachments[0].url.as_deref(), Some("https://media.example/preview.png"));
        };
        tokio::join!(server, client);
    }).await.unwrap();
}

#[tokio::test]
async fn iterates_messages_across_overlapping_pages_in_snowflake_order() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let message = |id: u64| {
                json!({
                    "id":id.to_string(),"channel_id":"10","author":{"id":"12","username":"bot"}
                })
            };
            let (socket, head, _) = read_request(&listener).await;
            assert!(
                head.starts_with("get /api/v1/channels/10/messages?limit=100&after=99 http/1.1")
            );
            let page: Vec<_> = (100..200).rev().map(message).collect();
            reply(socket, "200 OK", "", json!(page)).await;

            let (socket, head, _) = read_request(&listener).await;
            assert!(
                head.starts_with("get /api/v1/channels/10/messages?limit=100&after=199 http/1.1")
            );
            reply(
                socket,
                "200 OK",
                "",
                json!([message(199), message(201), message(200), message(200)]),
            )
            .await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let messages: Vec<_> = client
            .rest
            .iterate_messages("10", Some(MessageCursor::After("99")))
            .try_collect()
            .await
            .unwrap();
        let ids: Vec<_> = messages
            .into_iter()
            .map(|message| message.id.parse::<u64>().unwrap())
            .collect();
        assert_eq!(ids, (100..=201).collect::<Vec<_>>());
        server.await.unwrap();
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn sends_typed_embeds_and_normalizes_allowed_mentions() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["tts"], true);
            assert_eq!(body["nonce"], 42);
            assert_eq!(body["enforce_nonce"], true);
            assert_eq!(body["allowed_mentions"], json!({"parse":[],"users":["12"],"replied_user":false}));
            assert_eq!(body["embeds"], json!([{"title":"Report","color":0x112233,"description":"Ready","image":{"url":"attachment://preview.png"},"fields":[{"name":"Status","value":"OK","inline":true}]}]));
            reply(socket, "200 OK", "", json!({"id":"30","channel_id":"10","author":{"id":"12","username":"ada"},"embeds":[{
                "type":"rich","title":"Report","footer":{"text":"Summary","proxy_icon_url":"https://proxy.example/icon.png"},
                "image":{"url":"https://media.example/preview.png","width":640,"height":480},"children":[{"title":"Child"}]
            }]})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("patch /api/v1/channels/10/messages/30 http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"allowed_mentions":{"parse":[],"roles":[]},"embeds":[]}));
            reply(socket, "200 OK", "", json!({"id":"30","channel_id":"10","author":{"id":"12","username":"ada"}})).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let embed = EmbedBuilder::new().title("Report").description("Ready").color(0x112233).image(attachment_url("preview.png")).field("Status", "OK", true).build().unwrap();
        let invalid = MessageBody { nonce: Some(9_007_199_254_740_992u64.into()), ..MessageBody::text("oversized nonce") };
        assert!(matches!(client.rest.send_message("10", &invalid).await, Err(Error::Configuration(_))));
        let body = MessageBody { tts: Some(true), nonce: Some(42u64.into()), enforce_nonce: true, ..MessageBody::default() }.with_embeds(&[embed]).unwrap().with_allowed_mentions(AllowedMentions {
            users: Some(vec!["12".into()]), replied_user: Some(false), ..AllowedMentions::default()
        }).unwrap();
        let message = client.rest.send_message("10", &body).await.unwrap();
        let embed = message.typed_embeds().next().unwrap().unwrap();
        assert_eq!(embed.image.unwrap().width, Some(640));
        assert_eq!(embed.footer.unwrap().footer.text, "Summary");
        assert_eq!(embed.children[0].title.as_deref(), Some("Child"));
        client.rest.edit_message("10", "30", &MessageBody { allowed_mentions: Some(json!({"roles":[]})), ..MessageBody::default().with_embeds(&[]).unwrap() }).await.unwrap();
        server.await.unwrap();
    }).await.unwrap();
}
