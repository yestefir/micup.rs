use crate::support::discover;
use micup::{Error, MicupClient, SessionOptions, Shard, gateway::BeforeIdentify};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn before_identify_can_decline_a_fresh_shard_without_dialing() {
    timeout(Duration::from_secs(4), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let options = SessionOptions {
            shard: Shard { id: 2, count: 4 },
            before_identify: Some(BeforeIdentify::new(|shard| async move {
                assert_eq!((shard.id, shard.count), (2, 4));
                Err(Error::Configuration("identification denied by fixture"))
            })),
            ..SessionOptions::default()
        };
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let result = client.gateway(options, |_| async { Ok(()) }).await;
            assert!(matches!(
                result,
                Err(Error::Configuration("identification denied by fixture"))
            ));
        };
        tokio::join!(server, client);
        assert!(
            timeout(Duration::from_millis(100), listener.accept())
                .await
                .is_err()
        );
    })
    .await
    .unwrap();
}
