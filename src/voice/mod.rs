mod connection;
mod pcm;
mod player;
mod room;
mod source;

pub use connection::{VoiceConnection, VoiceConnectionEvent, VoiceConnectionOptions, VoiceStatus};
pub use pcm::scale_volume;
pub use player::{PcmTrack, PlaybackEnd, PlaybackEvent, PlaybackOptions, Player};
pub use room::{VoiceRoom, VoiceRoomEvent, VoiceTrack, VoiceTrackOptions};
pub use source::{AudioSource, FfmpegOptions};

use std::time::Duration;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
pub const FRAME_DURATION_MS: u32 = 20;
pub const SAMPLES_PER_CHANNEL: u32 = SAMPLE_RATE * FRAME_DURATION_MS / 1000;
pub const SAMPLES_PER_FRAME: usize = (SAMPLES_PER_CHANNEL * CHANNELS) as usize;
pub const BYTES_PER_FRAME: usize = SAMPLES_PER_FRAME * size_of::<i16>();
pub const DEFAULT_BITRATE: u32 = 96_000;
pub const MIN_BITRATE: u32 = 8_000;
pub const MAX_BITRATE: u32 = 512_000;
pub const MIN_VOLUME: f32 = 0.0;
pub const MAX_VOLUME: f32 = 2.0;
const FRAME_INTERVAL: Duration = Duration::from_millis(FRAME_DURATION_MS as u64);
