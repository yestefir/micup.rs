use crate::support::{discover, read_request, reply};
use micup::{Error, MicupClient, RestOptions, rest::Method};
use serde_json::json;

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
