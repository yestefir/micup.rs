use crate::{
    gateway::{next_packet, packet},
    support::discover,
};
use micup::{
    Error, MicupClient, Shard, ShardManagerOptions,
    gateway::{
        GuildMembersRequest, OP_IDENTIFY, OP_LAZY_REQUEST, OP_REQUEST_CHANNEL_MEMBER_COUNTS,
        OP_REQUEST_GUILD_COUNTS, OP_REQUEST_GUILD_MEMBERS, Subscription,
    },
};
use serde_json::json;
use std::{collections::BTreeMap, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::{Instant, timeout},
};
use tokio_tungstenite::{
    WebSocketStream, accept_async,
    tungstenite::protocol::{CloseFrame, frame::coding::CloseCode},
};

const SHARD_COUNT: u32 = 7;
const FIRST_GUILD: &str = "4194304";
const SECOND_GUILD: &str = "20971520";
const UNOWNED_GUILD: &str = "8388608";

async fn accept_shard(listener: &TcpListener) -> (u32, WebSocketStream<TcpStream>) {
    let mut socket = accept_async(listener.accept().await.unwrap().0)
        .await
        .unwrap();
    packet(
        &mut socket,
        json!({"op":10,"d":{"heartbeat_interval":30_000}}),
    )
    .await;
    let identify = next_packet(&mut socket).await;
    assert_eq!(identify["op"], OP_IDENTIFY);
    assert_eq!(identify["d"]["shard"][1], SHARD_COUNT);
    let shard = u32::try_from(identify["d"]["shard"][0].as_u64().unwrap()).unwrap();
    assert!([1, 5].contains(&shard));
    let guild = (u64::from(shard) << 22).to_string();
    packet(
        &mut socket,
        json!({"op":0,"t":"READY","s":1,"d":{
            "session_id":format!("shard-{shard}"), "user":{"id":"5"}, "guilds":[{"id":guild}]
        }}),
    )
    .await;
    (shard, socket)
}

async fn serve_shard(shard: u32, socket: &mut WebSocketStream<TcpStream>) {
    let expected_sizes: &[usize] = if shard == 1 { &[1, 100] } else { &[1] };
    let mut sizes = Vec::new();
    for index in 0..expected_sizes.len() {
        let request = next_packet(socket).await;
        assert_eq!(request["op"], OP_REQUEST_GUILD_COUNTS);
        let ids = request["d"]["guild_ids"].as_array().unwrap();
        sizes.push(ids.len());
        let counts: Vec<_> = ids
            .iter()
            .map(|id| {
                let numeric = id.as_str().unwrap().parse().unwrap();
                assert_eq!(Shard::for_guild(numeric, SHARD_COUNT), Some(shard));
                json!({"guild_id": id, "member_count": shard, "online_count": 0})
            })
            .collect();
        packet(
            socket,
            json!({"op":0,"t":"GUILD_COUNTS_UPDATE","s":index+2,"d":{
                "nonce":request["d"]["nonce"], "counts":counts
            }}),
        )
        .await;
    }
    sizes.sort_unstable();
    assert_eq!(sizes, expected_sizes);
    let subscriptions = next_packet(socket).await;
    assert_eq!(subscriptions["op"], OP_LAZY_REQUEST);
    let expected = if shard == 1 {
        json!({(FIRST_GUILD):{"active":true}})
    } else {
        json!({(SECOND_GUILD):{"typing":true}})
    };
    assert_eq!(subscriptions["d"]["subscriptions"], expected);
    let request = next_packet(socket).await;
    let nonce = &request["d"]["nonce"];
    if shard == 1 {
        assert_eq!(request["op"], OP_REQUEST_GUILD_MEMBERS);
        assert_eq!(request["d"]["guild_id"], FIRST_GUILD);
        assert_eq!(request["d"]["limit"], 1);
        packet(
            socket,
            json!({"op":0,"t":"GUILD_MEMBERS_CHUNK","s":4,"d":{
                "nonce":nonce,"guild_id":FIRST_GUILD,"chunk_index":0,"chunk_count":1,
                "members":[{"user":{"id":"51","username":"member"},"roles":[]}]
            }}),
        )
        .await;
    } else {
        assert_eq!(request["op"], OP_REQUEST_CHANNEL_MEMBER_COUNTS);
        assert_eq!(request["d"]["guild_id"], SECOND_GUILD);
        assert_eq!(request["d"]["channel_ids"], json!(["50"]));
        packet(socket, json!({"op":0,"t":"CHANNEL_MEMBER_COUNTS_UPDATE","s":3,"d":{
            "nonce":nonce,"counts":[{"guild_id":SECOND_GUILD,"channel_id":"50","member_count":12,"online_count":2}]
        }})).await;
    }
}

#[tokio::test]
async fn selected_shards_identify_at_the_configured_interval_and_route_batches() {
    timeout(Duration::from_secs(4), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let verified = Notify::new();
        let server = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (first, mut first_socket) = accept_shard(&listener).await;
            let identified_at = Instant::now();
            let (second, mut second_socket) = accept_shard(&listener).await;
            assert_ne!(first, second);
            assert!(identified_at.elapsed() >= Duration::from_millis(120));
            tokio::join!(
                serve_shard(first, &mut first_socket),
                serve_shard(second, &mut second_socket)
            );
            verified.notified().await;
            first_socket
                .close(Some(CloseFrame {
                    code: CloseCode::from(4004),
                    reason: "".into(),
                }))
                .await
                .unwrap();
        };
        let client = async {
            let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
                .await
                .unwrap();
            let manager = client
                .new_shard_manager_with_options(ShardManagerOptions {
                    shard_count: SHARD_COUNT,
                    shard_ids: Some(vec![5, 1]),
                    identify_interval: Duration::from_millis(150),
                    ..ShardManagerOptions::default()
                })
                .unwrap();
            assert_eq!(manager.shard_count(), SHARD_COUNT);
            assert_eq!(
                manager
                    .sessions()
                    .iter()
                    .map(|session| session.shard().id)
                    .collect::<Vec<_>>(),
                [1, 5]
            );
            assert!(manager.session(0).is_none());
            assert!(matches!(
                manager.for_guild("+4194304"),
                Err(Error::Configuration(_))
            ));
            assert!(matches!(
                manager.voice_grant(UNOWNED_GUILD),
                Err(Error::ShardNotOwned { shard_id: 2 })
            ));
            assert!(!manager.is_ready());
            let verify = async {
                futures_util::future::join_all(
                    manager
                        .sessions()
                        .iter()
                        .map(|session| session.wait_ready()),
                )
                .await;
                assert!(manager.is_ready());
                assert_eq!(manager.guild_count(), 2);
                assert_eq!(manager.for_guild(SECOND_GUILD).unwrap().shard().id, 5);
                assert!(matches!(
                    manager
                        .request_guild_counts(&[FIRST_GUILD, UNOWNED_GUILD])
                        .await,
                    Err(Error::ShardNotOwned { shard_id: 2 })
                ));

                let first_id = FIRST_GUILD.parse::<u64>().unwrap();
                let batch: Vec<_> = (first_id..=first_id + 100)
                    .map(|id| id.to_string())
                    .collect();
                let mut ids = vec![SECOND_GUILD, FIRST_GUILD];
                ids.extend(batch.iter().map(String::as_str));
                let counts = manager.request_guild_counts(&ids).await.unwrap();
                assert_eq!(counts.len(), 102);
                assert_eq!(
                    counts
                        .iter()
                        .filter(|entry| entry.member_count == 1)
                        .count(),
                    101
                );
                assert_eq!(
                    counts
                        .iter()
                        .find(|entry| entry.guild_id == SECOND_GUILD)
                        .unwrap()
                        .member_count,
                    5
                );

                let mut subscriptions = BTreeMap::from([
                    (
                        FIRST_GUILD.into(),
                        Subscription {
                            active: Some(true),
                            ..Subscription::default()
                        },
                    ),
                    (
                        SECOND_GUILD.into(),
                        Subscription {
                            typing: Some(true),
                            ..Subscription::default()
                        },
                    ),
                ]);
                subscriptions.insert(UNOWNED_GUILD.into(), Subscription::default());
                assert!(matches!(
                    manager.subscribe(&subscriptions).await,
                    Err(Error::ShardNotOwned { shard_id: 2 })
                ));
                subscriptions.remove(UNOWNED_GUILD);
                manager.subscribe(&subscriptions).await.unwrap();
                let query = GuildMembersRequest {
                    limit: 1,
                    ..GuildMembersRequest::default()
                };
                let (members, counts) = tokio::join!(
                    manager.request_members(FIRST_GUILD, &query),
                    manager.request_channel_member_counts(SECOND_GUILD, &["50"]),
                );
                assert_eq!(members.unwrap()[0].user.as_ref().unwrap().id, "51");
                assert_eq!(counts.unwrap()[0].member_count, 12);
                verified.notify_one();
            };
            let (result, ()) = tokio::join!(manager.run(|_| async { Ok(()) }), verify);
            assert!(matches!(result, Err(Error::GatewayClosed(4004))));
        };
        tokio::join!(server, client);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn rejects_invalid_shard_selections_and_identify_intervals() {
    timeout(Duration::from_secs(4), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let serve_discovery = async {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
        };
        let connect =
            async { MicupClient::connect_to(&format!("http://{addr}"), "test-token").await };
        let ((), client) = tokio::join!(serve_discovery, connect);
        let client = client.unwrap();
        for ids in [vec![], vec![1, 1], vec![4]] {
            assert!(matches!(
                client.new_shard_manager_with_options(ShardManagerOptions {
                    shard_count: 4,
                    shard_ids: Some(ids),
                    ..ShardManagerOptions::default()
                }),
                Err(Error::Configuration(_))
            ));
        }
        for identify_interval in [Duration::ZERO, Duration::MAX] {
            assert!(matches!(
                client.new_shard_manager_with_options(ShardManagerOptions {
                    identify_interval,
                    ..ShardManagerOptions::default()
                }),
                Err(Error::Configuration(_))
            ));
        }
    })
    .await
    .unwrap();
}
