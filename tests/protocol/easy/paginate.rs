use crate::{
    gateway::{next_packet, packet},
    support::{discover, read_request, reply},
};
use micup::{
    easy::{Client, ClientOptions, PageTarget, PaginateOptions, PaginateReason, PaginateResult},
    model::MessageBody,
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, sync::mpsc, time::timeout};
use tokio_tungstenite::accept_async;

#[tokio::test]
async fn paginates_inside_a_gateway_command_without_blocking_button_events() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let mut ws = accept_async(listener.accept().await.unwrap().0).await.unwrap();
            packet(&mut ws, json!({"op":10,"d":{"heartbeat_interval":30000}})).await;
            assert_eq!(next_packet(&mut ws).await["op"], 2);
            packet(&mut ws, json!({"op":0,"t":"READY","s":1,"d":{"session_id":"pagination","user":{"id":"9","username":"bot"}}})).await;
            packet(&mut ws, json!({"op":0,"t":"INTERACTION_CREATE","s":2,"d":{
                "id":"10","application_id":"9","token":"test","type":2,"data":{"name":"browse"},"user":{"id":"11","username":"reader"}
            }})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/10/test/callback http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["data"]["content"], "Page 1");
            assert_eq!(body["data"]["flags"], 64);
            let buttons = &body["data"]["components"][0]["components"];
            assert_eq!(buttons[0]["disabled"], true);
            assert_eq!(buttons[1]["label"], "1/2");
            let next = buttons[2]["custom_id"].as_str().unwrap();
            let stop = buttons[3]["custom_id"].as_str().unwrap();
            reply(socket, "200 OK", "", Value::Null).await;

            for (sequence, id, user, control) in [(3,"13","12",next),(4,"14","11",next),(5,"15","11",stop)] {
                packet(&mut ws, json!({"op":0,"t":"INTERACTION_CREATE","s":sequence,"d":{
                    "id":id,"application_id":"9","token":"test","type":3,"data":{"custom_id":control,"component_type":2},"user":{"id":user,"username":"reader"}
                }})).await;
            }
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/13/test/callback http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["data"]["flags"], 64);
            reply(socket, "200 OK", "", Value::Null).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/14/test/callback http/1.1"));
            let body: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(body["type"], 7);
            assert_eq!(body["data"]["content"], "Page 2");
            assert_eq!(body["data"]["components"][0]["components"][2]["disabled"], true);
            reply(socket, "200 OK", "", Value::Null).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/interactions/15/test/callback http/1.1"));
            assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({"type":7,"data":{"components":[]}}));
            reply(socket, "200 OK", "", Value::Null).await;
            let _ = futures_util::StreamExt::next(&mut ws).await;
        });

        let mut client = Client::connect_to(&format!("http://{addr}"), "test-token", ClientOptions::default()).await.unwrap();
        let pager = client.paginator();
        let (complete, mut result) = mpsc::channel(1);
        client.command("browse", move |mut interaction| {
            let pager = pager.clone();
            let complete = complete.clone();
            async move {
                let outcome = pager.paginate(PageTarget::Interaction(&mut interaction), 2, |page| async move {
                    Ok(MessageBody::text(format!("Page {}", page + 1)))
                }, PaginateOptions { ephemeral: true, timeout: Duration::from_secs(2), ..PaginateOptions::default() }).await?;
                complete.send(outcome).await.unwrap();
                Ok(())
            }
        }).unwrap();
        let verify = async {
            assert_eq!(result.recv().await.unwrap(), PaginateResult { reason: PaginateReason::Stopped, page: 1 });
            client.stop();
        };
        let (run, ()) = tokio::join!(client.run(), verify);
        run.unwrap();
        server.await.unwrap();
    }).await.unwrap();
}
