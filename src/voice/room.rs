use super::{
    CHANNELS, DEFAULT_BITRATE, MAX_BITRATE, MIN_BITRATE, PcmTrack, SAMPLE_RATE, SAMPLES_PER_FRAME,
};
use crate::{
    Error, Result,
    discovery::{is_loopback, parse},
    gateway::VoiceGrant,
};
use livekit::{
    ConnectionState, Room, RoomEvent, RoomOptions,
    options::{AudioEncoding, TrackPublishOptions},
    track::{LocalAudioTrack, LocalTrack, TrackSource},
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{AudioSourceOptions, RtcAudioSource, native::NativeAudioSource},
    },
};
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::{runtime::Handle, sync::broadcast, time::timeout};
use url::Url;

const RTC_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub enum VoiceRoomEvent {
    MemberJoined(String),
    MemberLeft(String),
    Reconnecting,
    Reconnected,
    Disconnected,
}

#[derive(Clone, Debug)]
pub struct VoiceTrackOptions {
    pub name: String,
    pub dtx: bool,
    pub red: bool,
    pub bitrate: Option<u32>,
}

impl Default for VoiceTrackOptions {
    fn default() -> Self {
        Self {
            name: "micup-audio".into(),
            dtx: false,
            red: true,
            bitrate: None,
        }
    }
}

#[derive(Clone)]
pub struct VoiceRoom(Arc<RoomInner>);

struct RoomInner {
    room: Arc<Room>,
    events: broadcast::Sender<VoiceRoomEvent>,
    closed: AtomicBool,
    runtime: Handle,
    close_lock: tokio::sync::Mutex<()>,
}

pub struct VoiceTrack {
    room: VoiceRoom,
    track: LocalAudioTrack,
    audio: NativeAudioSource,
    closed: AtomicBool,
}

impl VoiceRoom {
    pub async fn connect(grant: &VoiceGrant) -> Result<Self> {
        let endpoint = livekit_endpoint(grant)?;
        let mut options = RoomOptions::default();
        options.auto_subscribe = false;
        options.dynacast = false;
        let (room, mut incoming) = timeout(
            RTC_TIMEOUT,
            Room::connect(endpoint.as_str(), &grant.token, options),
        )
        .await
        .map_err(|_| livekit_error("connection"))?
        .map_err(|_| livekit_error("connection"))?;
        let inner = Arc::new(RoomInner {
            room: Arc::new(room),
            events: broadcast::channel(64).0,
            closed: AtomicBool::new(false),
            runtime: Handle::current(),
            close_lock: tokio::sync::Mutex::new(()),
        });
        let weak = Arc::downgrade(&inner);
        tokio::spawn(async move {
            while let Some(notice) = incoming.recv().await {
                let Some(inner) = weak.upgrade() else { break };
                let notice = match notice {
                    RoomEvent::ParticipantConnected(member) => {
                        VoiceRoomEvent::MemberJoined(member.identity().to_string())
                    }
                    RoomEvent::ParticipantDisconnected(member) => {
                        VoiceRoomEvent::MemberLeft(member.identity().to_string())
                    }
                    RoomEvent::Reconnecting => VoiceRoomEvent::Reconnecting,
                    RoomEvent::Reconnected => VoiceRoomEvent::Reconnected,
                    RoomEvent::Disconnected { .. } => {
                        if !inner.closed.swap(true, Ordering::AcqRel) {
                            let _ = inner.events.send(VoiceRoomEvent::Disconnected);
                        }
                        break;
                    }
                    _ => continue,
                };
                let _ = inner.events.send(notice);
            }
        });
        Ok(Self(inner))
    }

    pub fn events(&self) -> broadcast::Receiver<VoiceRoomEvent> {
        self.0.events.subscribe()
    }

    pub fn is_connected(&self) -> bool {
        !self.0.closed.load(Ordering::Acquire)
            && self.0.room.connection_state() == ConnectionState::Connected
    }

    pub fn member_count(&self) -> usize {
        self.0.room.remote_participants().len()
    }

    /// Publishes a PCM track. Writes accept up to 20 ms of stereo audio.
    pub async fn open_track(&self, options: VoiceTrackOptions) -> Result<VoiceTrack> {
        let bitrate = options.bitrate.unwrap_or(DEFAULT_BITRATE);
        if !self.is_connected()
            || options.name.trim().is_empty()
            || !(MIN_BITRATE..=MAX_BITRATE).contains(&bitrate)
        {
            return Err(livekit_error("track creation"));
        }
        let audio = NativeAudioSource::new(
            AudioSourceOptions {
                echo_cancellation: false,
                noise_suppression: false,
                auto_gain_control: false,
            },
            SAMPLE_RATE,
            CHANNELS,
            0,
        );
        let track = LocalAudioTrack::create_audio_track(
            &options.name,
            RtcAudioSource::Native(audio.clone()),
        );
        timeout(
            RTC_TIMEOUT,
            self.0.room.local_participant().publish_track(
                LocalTrack::Audio(track.clone()),
                TrackPublishOptions {
                    source: TrackSource::Microphone,
                    dtx: options.dtx,
                    red: options.red,
                    audio_encoding: Some(AudioEncoding {
                        max_bitrate: u64::from(bitrate),
                    }),
                    ..TrackPublishOptions::default()
                },
            ),
        )
        .await
        .map_err(|_| livekit_error("track publication"))?
        .map_err(|_| livekit_error("track publication"))?;
        let track = VoiceTrack {
            room: self.clone(),
            track,
            audio,
            closed: AtomicBool::new(false),
        };
        if !self.is_connected() {
            let _ = track.close().await;
            return Err(livekit_error("track publication"));
        }
        Ok(track)
    }

    pub async fn close(&self) -> Result<()> {
        let _close = self.0.close_lock.lock().await;
        if self.0.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        let result = timeout(RTC_TIMEOUT, self.0.room.close())
            .await
            .map_err(|_| livekit_error("room close"))?
            .map_err(|_| livekit_error("room close"));
        if result.is_ok() && !self.0.closed.swap(true, Ordering::AcqRel) {
            let _ = self.0.events.send(VoiceRoomEvent::Disconnected);
        }
        result
    }
}

impl VoiceTrack {
    pub async fn close(&self) -> Result<()> {
        if self.closed.swap(true, Ordering::AcqRel) || self.room.0.closed.load(Ordering::Acquire) {
            return Ok(());
        }
        self.audio.clear_buffer();
        let sid = self.track.sid();
        let participant = self.room.0.room.local_participant();
        timeout(RTC_TIMEOUT, participant.unpublish_track(&sid))
            .await
            .map_err(|_| livekit_error("track close"))?
            .map_err(|_| livekit_error("track close"))?;
        Ok(())
    }
}

impl PcmTrack for VoiceTrack {
    async fn write_frame(&self, samples: &[i16]) -> Result<()> {
        if self.closed.load(Ordering::Acquire) || self.room.0.closed.load(Ordering::Acquire) {
            return Err(livekit_error("audio write"));
        }
        if samples.len() < CHANNELS as usize
            || samples.len() > SAMPLES_PER_FRAME
            || !samples.len().is_multiple_of(CHANNELS as usize)
        {
            return Err(Error::Configuration("invalid Micup PCM frame length"));
        }
        let samples_per_channel = (samples.len() / CHANNELS as usize) as u32;
        self.audio
            .capture_frame(&AudioFrame {
                data: Cow::Borrowed(samples),
                sample_rate: SAMPLE_RATE,
                num_channels: CHANNELS,
                samples_per_channel,
            })
            .await
            .map_err(|_| livekit_error("audio write"))
    }

    fn clear(&self) {
        self.audio.clear_buffer();
    }
}

impl Drop for VoiceTrack {
    fn drop(&mut self) {
        if self.closed.swap(true, Ordering::AcqRel) || self.room.0.closed.load(Ordering::Acquire) {
            return;
        }
        let sid = self.track.sid();
        let room = self.room.clone();
        self.room.0.runtime.spawn(async move {
            let _ = timeout(
                RTC_TIMEOUT,
                room.0.room.local_participant().unpublish_track(&sid),
            )
            .await;
        });
    }
}

impl Drop for RoomInner {
    fn drop(&mut self) {
        if !self.closed.swap(true, Ordering::AcqRel) {
            let room = self.room.clone();
            self.runtime.spawn(async move {
                let _ = timeout(RTC_TIMEOUT, room.close()).await;
            });
        }
    }
}

fn livekit_endpoint(grant: &VoiceGrant) -> Result<Url> {
    if grant.p2p
        || grant.e2ee_key.as_deref().is_some_and(|key| !key.is_empty())
        || grant.token.trim().is_empty()
    {
        return Err(Error::Configuration(
            "Micup audio playback requires an unencrypted LiveKit voice grant",
        ));
    }
    let address = if grant.endpoint.contains("://") {
        Cow::Borrowed(grant.endpoint.as_str())
    } else {
        Cow::Owned(format!("wss://{}", grant.endpoint))
    };
    parse(&address, &["wss", "ws"])
        .filter(|url| url.scheme() == "wss" || is_loopback(url))
        .ok_or(Error::Configuration("invalid Micup LiveKit endpoint"))
}

fn livekit_error(operation: &'static str) -> Error {
    Error::LiveKit { operation }
}
