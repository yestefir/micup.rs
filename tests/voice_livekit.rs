#![cfg(feature = "voice")]

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::StreamExt;
use livekit::{
    Room, RoomEvent, RoomOptions, track::RemoteTrack,
    webrtc::audio_stream::native::NativeAudioStream,
};
use micup::{
    gateway::VoiceGrant,
    voice::{
        AudioSource, PlaybackEnd, PlaybackOptions, Player, SAMPLE_RATE, VoiceRoom,
        VoiceTrackOptions,
    },
};
use ring::hmac;
use serde_json::json;
use std::{
    io::Cursor,
    net::{TcpListener, UdpSocket},
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    process::{Child, Command},
    time::{sleep, timeout},
};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "set MICUP_TEST_LIVEKIT_BIN to an official LiveKit server executable"]
async fn publishes_pcm_to_a_second_livekit_participant() {
    timeout(Duration::from_secs(25), async {
        let (_server, endpoint, secret) = local_server().await;
        let subscriber = token(&secret, "subscriber", false);
        let publisher = token(&secret, "publisher", true);
        let (listener, mut notices) = Room::connect(&endpoint, &subscriber, RoomOptions::default())
            .await
            .unwrap();
        let room = VoiceRoom::connect(&VoiceGrant {
            guild_id: "10".into(),
            channel_id: "20".into(),
            connection_id: "smoke".into(),
            endpoint,
            token: publisher,
            p2p: false,
            e2ee_key: None,
        })
        .await
        .unwrap();
        let player = Player::new(room.open_track(VoiceTrackOptions::default()).await.unwrap());
        let pcm: Vec<_> = (0..SAMPLE_RATE * 2)
            .flat_map(|index| {
                let sample = (8000.0
                    * (std::f32::consts::TAU * 440.0 * index as f32 / SAMPLE_RATE as f32).sin())
                    as i16;
                [sample, sample].into_iter().flat_map(i16::to_le_bytes)
            })
            .collect();
        let playback = player.play(
            AudioSource::pcm(Cursor::new(pcm)),
            PlaybackOptions::default(),
        );
        let receive = async {
            let track = loop {
                if let RoomEvent::TrackSubscribed {
                    track: RemoteTrack::Audio(track),
                    ..
                } = notices.recv().await.unwrap()
                {
                    break track;
                }
            };
            let mut incoming = NativeAudioStream::new(track.rtc_track(), SAMPLE_RATE as i32, 2);
            while let Some(frame) = incoming.next().await {
                if frame.data.iter().any(|sample| sample.unsigned_abs() > 200) {
                    return;
                }
            }
            panic!("LiveKit did not relay audible audio");
        };
        let (outcome, ()) = tokio::join!(playback, receive);
        assert_eq!(outcome.unwrap(), PlaybackEnd::Completed);
        room.close().await.unwrap();
        listener.close().await.unwrap();
    })
    .await
    .unwrap();
}

const API_KEY: &str = "micup-voice-test";
const ROOM_NAME: &str = "micup-local-smoke";

async fn local_server() -> (Child, String, String) {
    let bin = std::env::var_os("MICUP_TEST_LIVEKIT_BIN").expect("set MICUP_TEST_LIVEKIT_BIN");
    let signal = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let tcp = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let udp = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let ports = [
        signal.local_addr().unwrap().port(),
        tcp.local_addr().unwrap().port(),
        udp.local_addr().unwrap().port(),
    ];
    let mut secret = [0; 32];
    getrandom::fill(&mut secret).unwrap();
    let secret = URL_SAFE_NO_PAD.encode(secret);
    let config = format!(
        "port: {}\nbind_addresses: [127.0.0.1]\nrtc:\n  node_ip: 127.0.0.1\n  enable_loopback_candidate: true\n  tcp_port: {}\n  udp_port: {}\nkeys:\n  {API_KEY}: {secret}\n",
        ports[0], ports[1], ports[2],
    );
    drop((signal, tcp, udp));
    let mut command = Command::new(bin);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .args(["--config-body", &config])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let addr = ("127.0.0.1", ports[0]);
    loop {
        assert!(
            child.try_wait().unwrap().is_none(),
            "LiveKit exited during startup"
        );
        if tokio::net::TcpStream::connect(addr).await.is_ok() {
            return (child, format!("ws://127.0.0.1:{}", ports[0]), secret);
        }
        sleep(Duration::from_millis(50)).await;
    }
}

fn token(secret: &str, identity: &str, publish: bool) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(
        json!({
            "iss":API_KEY,"sub":identity,"nbf":now-5,"exp":now+120,
            "video":{"roomJoin":true,"room":ROOM_NAME,"canPublish":publish,"canSubscribe":!publish}
        })
        .to_string(),
    );
    let content = format!("{header}.{payload}");
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(hmac::sign(&key, content.as_bytes()));
    format!("{content}.{signature}")
}
