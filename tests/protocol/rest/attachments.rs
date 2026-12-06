use crate::support::{discover, read_request, reply};
use micup::{
    MicupClient,
    model::MessageBody,
    rest::{AttachmentUpload, MessageFile},
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn uploads_ordered_signed_parts_and_sends_multipart_message() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/10/attachments http/1.1"));
            assert!(head.contains("authorization: bot test-token\r\n"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
                "attachments":[{"id":0,"filename":"report.txt","file_size":5,"content_type":"application/octet-stream"}]
            }));
            reply(socket, "200 OK", "", json!({"attachments":[{
                "upload_filename":"unique-report",
                "upload_mode":"multipart","upload_id":"request-upload","part_size":3,
                "parts":[{"part_number":2,"upload_url":format!("http://{addr}/part/2?sig=abc")},
                         {"part_number":1,"upload_url":format!("http://{addr}/part/1?sig=abc")}]
            }]})).await;

            for (index, expected) in [(1, "abc"), (2, "de")] {
                let (socket, head, body) = read_request(&listener).await;
                assert!(head.starts_with(&format!("put /part/{index}?sig=abc http/1.1")));
                assert!(!head.contains("authorization:"));
                assert_eq!(body, expected.as_bytes());
                reply(socket, "200 OK", "", Value::Null).await;
            }
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/10/attachments/complete http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({
                "uploads":[{"upload_filename":"unique-report","upload_id":"request-upload"}]
            }));
            reply(socket, "200 OK", "", Value::Null).await;

            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/10/messages http/1.1"));
            let boundary = head.lines().find_map(|header| header.strip_prefix("content-type: multipart/form-data; boundary=")).unwrap();
            let multipart = String::from_utf8(body).unwrap();
            let parts: Vec<_> = multipart.split(&format!("--{boundary}")).collect();
            let payload = parts[1].split_once("\r\n\r\n").unwrap().1.trim();
            assert_eq!(serde_json::from_str::<Value>(payload).unwrap(), json!({
                "content":"files", "attachments":[
                    {"id":0,"filename":"inline.txt"},
                    {"id":1,"filename":"report.txt","upload_filename":"unique-report",
                     "file_size":5,"content_type":"application/octet-stream"}
                ]
            }));
            assert!(parts[2].contains("name=\"files[0]\"; filename=\"inline.txt\""));
            assert!(parts[2].ends_with("\r\n\r\ninline bytes\r\n"));
            reply(socket, "200 OK", "", json!({
                "id":"11","channel_id":"10","author":{"id":"12","username":"bot"},"content":"files"
            })).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        let upload = AttachmentUpload::new("report.txt", "abcde");
        let signed_file = client.rest.upload_attachment("10", &upload).await.unwrap();
        let message = MessageBody { uploads: vec![signed_file], ..MessageBody::text("files") };
        let files = [MessageFile::new("inline.txt", "inline bytes")];
        let sent = client.rest.send_message_with_files("10", &message, &files).await.unwrap();
        assert_eq!(sent.id, "11");
        server.await.unwrap();
    }).await.unwrap();
}
