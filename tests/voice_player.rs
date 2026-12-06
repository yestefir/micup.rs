#![cfg(feature = "voice")]

use micup::{
    Error, Result,
    voice::{
        AudioSource, PcmTrack, PlaybackEnd, PlaybackEvent, PlaybackOptions, Player,
        SAMPLES_PER_FRAME,
    },
};
use std::{
    io::Cursor,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncWriteExt, duplex},
    time::timeout,
};

#[derive(Clone, Default)]
struct Recording(Arc<Mutex<Vec<Vec<i16>>>>);

impl PcmTrack for Recording {
    async fn write_frame(&self, frame: &[i16]) -> Result<()> {
        self.0.lock().unwrap().push(frame.to_vec());
        Ok(())
    }
}

fn samples(values: &[i16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect()
}

#[tokio::test]
async fn raw_playback_scales_and_pads_the_final_stereo_frame() {
    let track = Recording::default();
    let player = Player::new(track.clone());
    assert_eq!(player.set_volume(3.0).unwrap(), 2.0);
    player.set_volume(2.0).unwrap();
    let mut pcm = vec![20_000; SAMPLES_PER_FRAME];
    pcm.extend([-20_000, 1_000]);
    let result = player
        .play(
            AudioSource::pcm(Cursor::new(samples(&pcm))),
            PlaybackOptions::default(),
        )
        .await
        .unwrap();
    assert_eq!(result, PlaybackEnd::Completed);
    let captured = track.0.lock().unwrap();
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0], vec![i16::MAX; SAMPLES_PER_FRAME]);
    assert_eq!(&captured[1][..3], &[i16::MIN, 2_000, 0]);
    assert!(captured[1][2..].iter().all(|sample| *sample == 0));
}

#[tokio::test]
async fn replacing_a_paused_track_stops_it_and_releases_the_player() {
    timeout(Duration::from_secs(3), async {
        let track = Recording::default();
        let player = Player::new(track.clone());
        let mut events = player.events();
        let (reader, mut writer) = duplex(4096);
        let old = tokio::spawn({
            let player = player.clone();
            async move {
                player
                    .play(AudioSource::pcm(reader), PlaybackOptions::default())
                    .await
            }
        });
        assert!(matches!(
            events.recv().await.unwrap(),
            PlaybackEvent::Started
        ));
        assert!(player.pause());
        assert!(!player.pause());
        writer
            .write_all(&samples(&[1; SAMPLES_PER_FRAME]))
            .await
            .unwrap();
        assert!(player.paused());
        let outcome = player
            .play(
                AudioSource::pcm(Cursor::new(samples(&[2; SAMPLES_PER_FRAME]))),
                PlaybackOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(old.await.unwrap().unwrap(), PlaybackEnd::Stopped);
        assert_eq!(outcome, PlaybackEnd::Completed);
        assert!(!player.resume());
        assert!(!player.skip());
        assert_eq!(&*track.0.lock().unwrap(), &[vec![2; SAMPLES_PER_FRAME]]);
        assert!(!player.playing());
        assert!(matches!(
            player.set_volume(f32::NAN),
            Err(Error::Configuration(_))
        ));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn playback_controls_report_only_active_state_changes() {
    timeout(Duration::from_secs(3), async {
        let player = Player::new(Recording::default());
        let mut events = player.events();
        let (reader, _writer) = duplex(4096);
        let playback = tokio::spawn({
            let player = player.clone();
            async move {
                player
                    .play(AudioSource::pcm(reader), PlaybackOptions::default())
                    .await
            }
        });
        assert!(matches!(
            events.recv().await.unwrap(),
            PlaybackEvent::Started
        ));
        assert!(player.pause());
        assert!(!player.pause());
        assert!(player.resume());
        assert!(!player.resume());
        assert!(player.skip());
        assert!(!player.stop());
        assert_eq!(playback.await.unwrap().unwrap(), PlaybackEnd::Stopped);
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires FFmpeg on PATH or in FFMPEG_PATH"]
async fn decodes_an_encoded_wav_stream_through_ffmpeg() {
    timeout(Duration::from_secs(10), async {
        let track = Recording::default();
        let player = Player::new(track.clone());
        let pcm = samples(&[5000; SAMPLES_PER_FRAME * 2]);
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(pcm.len() as u32 + 36).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&192_000u32.to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        wav.extend_from_slice(&pcm);
        let outcome = player
            .play(
                AudioSource::encoded(Cursor::new(wav)),
                PlaybackOptions::default(),
            )
            .await
            .unwrap();
        assert_eq!(outcome, PlaybackEnd::Completed);
        assert_eq!(
            &*track.0.lock().unwrap(),
            &[vec![5000; SAMPLES_PER_FRAME], vec![5000; SAMPLES_PER_FRAME]]
        );
    })
    .await
    .unwrap();
}
