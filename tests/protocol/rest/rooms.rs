use crate::support::{discover, read_request, reply};
use micup::{
    Error, MicupClient,
    model::Patch,
    rest::{
        SoundAudio, SoundboardSoundInput, StageBoard, StageEffect, StageHostCharacter,
        StageHostInput, StageScore, StageTvInput, TournamentGame, TournamentInput, TournamentSize,
        TournamentTable, VoiceRoomStageInput,
    },
};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::{net::TcpListener, time::timeout};

#[tokio::test]
async fn sends_soundboard_and_notification_audio_as_base64() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(
                &listener,
                &format!("http://{addr}/api"),
                &format!("ws://{addr}/gateway"),
            )
            .await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/guilds/10/soundboard-sounds http/1.1"));
            assert_eq!(
                decode(&body),
                json!({"name":"Bip","volume":0.25,"audio":"AAEC"})
            );
            reply(socket, "200 OK", "", json!({
                "id":"43","guild_id":"10","creator_id":"20","name":"Bip","asset_hash":"hash",
                "extension":"ogg","size_bytes":3,"duration_ms":500,"volume":0.25,
                "created_at":"2026-12-06T00:00:00Z","version":1,"url":"https://media.test/sound.ogg"
            })).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("put /api/v1/channels/90/notification-sound http/1.1"));
            assert!(head.contains("x-audit-log-reason: test%20sound\r\n"));
            assert_eq!(decode(&body), json!({"audio":"BAUG"}));
            reply(socket, "200 OK", "", Value::Null).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token")
            .await
            .unwrap();
        assert!(matches!(
            SoundAudio::Base64("data:audio/ogg;base64,AAEC").encode(),
            Err(Error::Configuration(_))
        ));
        let sound = client
            .rest
            .create_soundboard_sound(
                "10",
                SoundboardSoundInput {
                    name: "Bip",
                    audio: SoundAudio::Bytes(&[0, 1, 2]),
                    volume: Some(0.25),
                },
            )
            .await
            .unwrap();
        assert_eq!(sound.duration_ms, 500);
        client
            .rest
            .set_channel_notification_sound("90", SoundAudio::Base64("BAUG"), Some("test sound"))
            .await
            .unwrap();
        server.await.unwrap();
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn sets_room_stage_and_reorders_a_versioned_tournament() {
    timeout(Duration::from_secs(6), async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            discover(&listener, &format!("http://{addr}/api"), &format!("ws://{addr}/gateway")).await;
            let (socket, head, _) = read_request(&listener).await;
            assert!(head.starts_with("get /api/v1/channels/90/voice-room/stage http/1.1"));
            reply(socket, "200 OK", "", json!({"stage":null})).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("put /api/v1/channels/90/voice-room/stage http/1.1"));
            assert_eq!(decode(&body), json!({
                "tv":{"type":"board","title":"Puan","scores":[{"name":"Ada","value":4,"user_id":"12"}]},
                "host":{"character":"ithp-gunluk"},"ttl_seconds":600
            }));
            reply(socket, "200 OK", "", json!({
                "v":1,"bot":{"id":"20","name":"Bot","avatar":null},"written_at":100,"expires_at":700,
                "tv":{"type":"board","style":"sade","title":"Puan","text":"","scores":[],"buttons":null,"accent":null},
                "host":{"character":"ithp-gunluk","shirt":0}
            })).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/90/voice-room/stage/effects http/1.1"));
            assert_eq!(decode(&body), json!({"type":"host_emote","emote":"emoji","emoji":"👋"}));
            reply(socket, "200 OK", "", Value::Null).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("post /api/v1/channels/90/voice-room/tournament http/1.1"));
            assert_eq!(decode(&body), json!({"game":"arm_wrestle","size":4,"table":{"slot":"west"}}));
            reply(socket, "200 OK", "", tournament(7)).await;
            let (socket, head, body) = read_request(&listener).await;
            assert!(head.starts_with("put /api/v1/channels/90/voice-room/tournament/order http/1.1"));
            assert_eq!(decode(&body), json!({"version":7,"user_ids":["13","12"]}));
            reply(socket, "200 OK", "", tournament(8)).await;
        });
        let client = MicupClient::connect_to(&format!("http://{addr}"), "test-token").await.unwrap();
        assert!(client.rest.voice_room_stage("90").await.unwrap().is_none());
        let invalid = VoiceRoomStageInput {
            tv: Some(StageTvInput::Board(StageBoard { title: Patch::Set("Bad\u{202e}".into()), ..StageBoard::default() })),
            ..VoiceRoomStageInput::default()
        };
        assert!(matches!(client.rest.set_voice_room_stage("90", &invalid).await, Err(Error::Configuration(_))));
        let display = VoiceRoomStageInput {
            tv: Some(StageTvInput::Board(StageBoard {
                title: Patch::Set("Puan".into()),
                scores: Some(vec![StageScore { name: "Ada".into(), value: 4, user_id: Some("12".into()) }]),
                ..StageBoard::default()
            })),
            host: Some(StageHostInput { character: Some(StageHostCharacter::Gunluk), shirt: None }),
            ttl_seconds: Some(600),
        };
        assert_eq!(client.rest.set_voice_room_stage("90", &display).await.unwrap().bot.id, "20");
        client.rest.voice_room_stage_effect("90", &StageEffect::Emoji("👋".into())).await.unwrap();
        let input = TournamentInput { game: TournamentGame::ArmWrestle, size: TournamentSize::Four, table: Some(TournamentTable::Slot { slot: "west".into() }) };
        let room = client.rest.open_room_tournament("90", &input).await.unwrap();
        assert!(matches!(client.rest.reorder_room_tournament("90", room.ver, &["12","12"]).await, Err(Error::Configuration(_))));
        let reordered = client.rest.reorder_room_tournament("90", room.ver, &["13","12"]).await.unwrap();
        assert_eq!(reordered.ver, 8);
        server.await.unwrap();
    }).await.unwrap();
}

fn decode(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap()
}

fn tournament(version: u64) -> Value {
    json!({
        "v":1,"id":"tour","ver":version,"game":"arm_wrestle","size":4,"status":"registration",
        "entrants":["13","12"],"rounds":[],"cur":null,"champion":null,"t":1000
    })
}
