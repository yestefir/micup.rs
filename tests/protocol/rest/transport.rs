use crate::support::{discover, read_request, reply};
use micup::{
    ClientLog, Error, Logger, MicupClient, MicupClientOptions, PermissionDenial, RestOptions,
    model::MessageBody,
    rest::{Method, RequestOptions},
};

#[tokio::test]
async fn api_errors_expose_typed_fields_and_response_metadata() {
    use serde_json::{Value, json};
    use std::time::Duration;
    use tokio::{net::TcpListener, time::timeout};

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
            let (socket, _, _) = read_request(&listener).await;
            reply(
                socket,
                "400 Bad Request",
                "x-request-id: req-123\r\nx-ratelimit-global: true\r\n",
                json!({
                    "code":"INVALID_FORM_BODY","message":"bad request","retry_after":0.25,
                    "errors":[{"path":"name","code":"TOO_SHORT","message":"too short"},
                        {"path":4,"code":"bad","message":"filtered"}]
                }),
            )
            .await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let error = client
            .rest
            .request::<Value>(Method::GET, &["users", "10"], &[], None)
            .await
            .unwrap_err();
        let Error::Api(error) = error else {
            panic!("expected API error");
        };
        assert_eq!(error.status.as_u16(), 400);
        assert_eq!(error.code.as_deref(), Some("INVALID_FORM_BODY"));
        assert_eq!(error.message.as_deref(), Some("bad request"));
        assert_eq!(error.request_id.as_deref(), Some("req-123"));
        assert!(error.global);
        assert!(error.retry_after.is_some());
        assert_eq!(error.errors.len(), 1);
        assert_eq!(error.errors[0].path, "name");
        assert!(error.has_field_code("TOO_SHORT"));
        assert!(format!("{error}").contains("name: too short"));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn api_error_retry_after_accepts_http_date_headers() {
    use serde_json::Value;
    use std::time::Duration;
    use time::{OffsetDateTime, format_description::well_known::Rfc2822};
    use tokio::{net::TcpListener, time::timeout};

    timeout(Duration::from_secs(5), async {
        let retry_at = (OffsetDateTime::now_utc() + time::Duration::seconds(5))
            .format(&Rfc2822)
            .unwrap()
            .replace("+0000", "GMT");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, _, _) = read_request(&listener).await;
            reply(
                socket,
                "429 Too Many Requests",
                &format!("retry-after: {retry_at}\r\n"),
                json!({"code":"RATE_LIMITED"}),
            )
            .await;
        });
        let client = MicupClient::connect_to_with_rest_options(
            &format!("http://{addr}"),
            "test-token",
            RestOptions {
                max_attempts: 1,
                ..RestOptions::default()
            },
        )
        .await
        .unwrap();
        let error = client
            .rest
            .request::<Value>(Method::GET, &["users", "10"], &[], None)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Api(ref api) if api.retry_after.is_some_and(|delay| delay >= Duration::from_secs(1) && delay <= Duration::from_secs(5))));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn logs_permission_denials_once_without_exposing_the_url_or_error_body() {
    use std::sync::{Arc, Mutex};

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
            for _ in 0..2 {
                let (socket, head, _) = read_request(&listener).await;
                assert!(head.starts_with("get /api/v1/webhooks/20/callback-secret http/1.1"));
                reply(
                    socket,
                    "403 Forbidden",
                    "",
                    json!({"code":"MISSING_PERMISSIONS","message":"body-secret"}),
                )
                .await;
            }
        });
        let entries = Arc::new(Mutex::new(Vec::new()));
        let output = entries.clone();
        let client = MicupClient::connect_to_with_options(
            &format!("http://{addr}"),
            "bot-secret",
            MicupClientOptions {
                rest: RestOptions {
                    rejected_request_limit: 0,
                    ..RestOptions::default()
                },
                logger: Some(Logger::new(move |entry| output.lock().unwrap().push(entry))),
            },
        )
        .await
        .unwrap();
        for _ in 0..2 {
            let result = client
                .rest
                .request::<Value>(
                    Method::GET,
                    &["webhooks", "20", "callback-secret"],
                    &[],
                    None,
                )
                .await;
            assert!(matches!(result, Err(Error::Api(error)) if error.status == 403));
        }
        server.await.unwrap();
        let entries = entries.lock().unwrap();
        assert!(matches!(
            &entries[..],
            [ClientLog::PermissionDenied {
                method: Method::GET,
                guild_id: None,
                reason: PermissionDenial::MissingPermissions
            }]
        ));
        assert!(!format!("{entries:?}").contains("secret"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn applies_configured_retry_budget_and_rejection_guard() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/users/9 http/1.1"));
            reply(socket, "503 Service Unavailable", "", json!({"code":"UNAVAILABLE"})).await;
            for _ in 0..2 {
                let (socket, head, _) = read_request(&listener).await;
                assert!(head.starts_with("get /api/v1/users/10 http/1.1"));
                assert!(head.contains("authorization: bot test-token\r\n"));
                reply(socket, "403 Forbidden", "", json!({"code":"MISSING_ACCESS","message":"forbidden"})).await;
            }
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/users/10 http/1.1"));
            assert!(!head.contains("authorization:"));
            reply(socket, "200 OK", "", json!({"anonymous":true})).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/users/11 http/1.1"));
            reply(socket, "200 OK", "", json!({"id":"11","username":"ada"})).await;
        });
        let client = MicupClient::connect_to_with_rest_options(&format!("http://{addr}"), "test-token", RestOptions {
            max_attempts: 1, rejected_request_limit: 2,
        }).await.unwrap();
        assert!(matches!(client.rest.get_user("9").await, Err(Error::Api(error)) if error.status == 503));
        for _ in 0..3 {
            let error = client.rest.get_user("10").await.unwrap_err();
            assert!(matches!(error, Error::Api(error) if error.status == 403 && error.code.as_deref() == Some("MISSING_ACCESS")));
        }
        let anonymous: Value = client.rest.request_with(Method::GET, &["users","10"], None, RequestOptions { anonymous: true, ..RequestOptions::default() }).await.unwrap();
        assert_eq!(anonymous["anonymous"], true);
        assert_eq!(client.rest.get_user("11").await.unwrap().username, "ada");
        server.await.unwrap();
    }).await.unwrap();
}
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn concurrent_rest_requests_only_wait_on_their_own_bucket() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let channel = ["channels", "42"];
        let message = ["channels", "42", "messages", "15"];
        let (in_flight, started) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let bucket = "x-ratelimit-bucket: sample\r\n";
            for path in ["/api/v1/channels/42", "/api/v1/channels/42/messages/15"] {
                let (socket, head, _) = read_request(&listener).await;
                assert!(head.starts_with(&format!("get {path} http/1.1")));
                reply(socket, "200 OK", bucket, json!({})).await;
            }
            let (held, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/42 http/1.1"));
            in_flight.send(()).unwrap();
            let (independent, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/43 http/1.1"));
            reply(independent, "200 OK", bucket, json!({"independent":true})).await;
            reply(held, "200 OK", bucket, json!({"held":true})).await;
            let (waiting, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/42/messages/15 http/1.1"));
            reply(waiting, "200 OK", bucket, json!({"same_bucket":true})).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        for path in [&channel[..], &message[..]] {
            client
                .rest
                .request::<Value>(Method::GET, path, &[], None)
                .await
                .unwrap();
        }
        let held = client
            .rest
            .request::<Value>(Method::GET, &channel, &[], None);
        let concurrent = async {
            started.await.unwrap();
            tokio::join!(
                client
                    .rest
                    .request::<Value>(Method::GET, &message, &[], None),
                client
                    .rest
                    .request::<Value>(Method::GET, &["channels", "43"], &[], None),
            )
        };
        let (held, (waiting, independent)) = tokio::join!(held, concurrent);
        assert_eq!(held.unwrap()["held"], true);
        assert_eq!(waiting.unwrap()["same_bucket"], true);
        assert_eq!(independent.unwrap()["independent"], true);
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn discovers_and_retries_message_using_advertised_api_path() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let origin = format!("http://{addr}");
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api/"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            for attempt in 0..2 {
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
                assert!(head.contains("authorization: bot test-token\r\n"));
                assert_eq!(
                    serde_json::from_slice::<Value>(&body).unwrap(),
                    json!({"content": "pong"})
                );
                if attempt == 0 {
                    reply(
                        socket,
                        "429 Too Many Requests",
                        "retry-after: 0.025\r\n",
                        json!({"global": true}),
                    )
                    .await;
                } else {
                    reply(
                        socket,
                        "200 OK",
                        "",
                        json!({
                            "id": "11", "channel_id": "10",
                            "author": {"id": "12", "username": "bot", "bot": true},
                            "content": "pong"
                        }),
                    )
                    .await;
                }
            }
        });
        let client = MicupClient::connect_to(&origin, "test-token")
            .await
            .unwrap();
        assert!(matches!(
            client
                .rest
                .request::<Value>(Method::GET, &["..", "outside"], &[], None)
                .await,
            Err(Error::Configuration(_))
        ));
        let message = client
            .rest
            .send_message("10", &MessageBody::text("pong"))
            .await
            .unwrap();
        assert_eq!(message.id, "11");
        assert!(message.author.bot);
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn refuses_cross_origin_api_discovery() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, "http://localhost:1/api", &format!("ws://{addr}")).await;
        });
        assert!(matches!(
            MicupClient::connect_to(&format!("http://{addr}"), "test-token").await,
            Err(Error::Discovery("Micup API origin mismatch"))
        ));
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn uses_utf8_audit_reason_and_anonymous_requests() {
    timeout(Duration::from_secs(5), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api/v1/"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/guilds/10?limit=5 http/1.1"));
            assert!(head.contains("x-audit-log-reason: t%c3%bcrk%c3%a7e%20neden%20%2f\r\n"));
            assert!(!head.contains("authorization:"));
            reply(socket, "200 OK", "", json!({"id":"10"})).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        let response: Value = client
            .rest
            .request_with(
                Method::GET,
                &["guilds", "10"],
                None,
                RequestOptions {
                    query: &[("limit", "5")],
                    anonymous: true,
                    audit_reason: Some(" Türkçe neden / "),
                    ..RequestOptions::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(response["id"], "10");
        server.await.unwrap();
    })
    .await
    .unwrap();
}
