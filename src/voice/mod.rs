mod connection;
mod player;
mod room;
mod source;

pub use connection::{VoiceConnection, VoiceConnectionEvent, VoiceConnectionOptions, VoiceStatus};
pub use player::{PcmTrack, PlaybackEnd, PlaybackEvent, PlaybackOptions, Player};
pub use room::{VoiceRoom, VoiceRoomEvent, VoiceTrack, VoiceTrackOptions};
pub use source::{AudioSource, FfmpegOptions};

use std::time::Duration;

pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;
pub const SAMPLES_PER_CHANNEL: u32 = SAMPLE_RATE / 100;
pub const SAMPLES_PER_FRAME: usize = (SAMPLES_PER_CHANNEL * CHANNELS) as usize;
const FRAME_INTERVAL: Duration = Duration::from_millis(10);
