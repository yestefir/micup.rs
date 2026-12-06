use super::{
    AudioSource, FRAME_INTERVAL, FfmpegOptions, MAX_VOLUME, MIN_VOLUME, VoiceTrack,
    pcm::scale_volume_in_place, source::PcmReader,
};
use crate::{Error, Result};
use std::{
    future::Future,
    sync::{Arc, Mutex},
};
use tokio::{
    sync::{Mutex as AsyncMutex, broadcast, watch},
    time::{Instant, sleep_until},
};

pub trait PcmTrack: Send + Sync + 'static {
    fn write_frame(&self, samples: &[i16]) -> impl Future<Output = Result<()>> + Send;

    fn clear(&self) {}
}

#[derive(Clone, Debug, Default)]
pub struct PlaybackOptions {
    pub volume: Option<f32>,
    pub ffmpeg: FfmpegOptions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackEnd {
    Completed,
    Stopped,
}

#[derive(Clone, Debug)]
pub enum PlaybackEvent {
    Started,
    Finished(PlaybackEnd),
    Failed(String),
}

pub struct Player<T = VoiceTrack>(Arc<PlayerInner<T>>);

impl<T> Clone for Player<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

struct PlayerInner<T> {
    track: T,
    turn: AsyncMutex<()>,
    state: Mutex<State>,
    events: broadcast::Sender<PlaybackEvent>,
}

struct State {
    active: Option<TrackControl>,
    volume: f32,
}

struct TrackControl {
    id: Arc<()>,
    signals: watch::Sender<Control>,
}

#[derive(Clone, Copy)]
struct Control {
    paused: bool,
    stopped: bool,
    volume: f32,
}

struct Lease<'a, T> {
    player: &'a PlayerInner<T>,
    id: Arc<()>,
}

struct Playing<'a, T: PcmTrack> {
    player: &'a PlayerInner<T>,
    unfinished: bool,
}

impl<T: PcmTrack> Player<T> {
    pub fn new(track: T) -> Self {
        Self(Arc::new(PlayerInner {
            track,
            turn: AsyncMutex::new(()),
            state: Mutex::new(State {
                active: None,
                volume: 1.0,
            }),
            events: broadcast::channel(32).0,
        }))
    }

    pub fn events(&self) -> broadcast::Receiver<PlaybackEvent> {
        self.0.events.subscribe()
    }

    pub fn playing(&self) -> bool {
        self.0
            .state
            .lock()
            .expect("player lock poisoned")
            .active
            .as_ref()
            .is_some_and(|active| !active.signals.borrow().stopped)
    }

    pub fn paused(&self) -> bool {
        self.0
            .state
            .lock()
            .expect("player lock poisoned")
            .active
            .as_ref()
            .is_some_and(|active| active.signals.borrow().paused)
    }

    pub fn volume(&self) -> f32 {
        self.0.state.lock().expect("player lock poisoned").volume
    }

    pub fn set_volume(&self, volume: f32) -> Result<()> {
        validate_volume(volume)?;
        let mut state = self.0.state.lock().expect("player lock poisoned");
        state.volume = volume;
        if let Some(active) = &state.active {
            active
                .signals
                .send_modify(|control| control.volume = volume);
        }
        Ok(())
    }

    pub fn pause(&self) -> bool {
        self.control(
            |state| !state.stopped && !state.paused,
            |state| state.paused = true,
        )
    }

    pub fn resume(&self) -> bool {
        self.control(
            |state| !state.stopped && state.paused,
            |state| state.paused = false,
        )
    }

    pub fn skip(&self) -> bool {
        self.control(
            |state| !state.stopped,
            |state| {
                state.stopped = true;
                state.paused = false;
            },
        )
    }

    pub fn stop(&self) -> bool {
        self.skip()
    }

    fn control(
        &self,
        should_change: impl FnOnce(&Control) -> bool,
        change: impl FnOnce(&mut Control),
    ) -> bool {
        let state = self.0.state.lock().expect("player lock poisoned");
        if let Some(active) = &state.active {
            if !should_change(&active.signals.borrow()) {
                return false;
            }
            active.signals.send_modify(change);
            true
        } else {
            false
        }
    }

    /// Streams a track to completion. Starting a new track stops the current one.
    pub async fn play(&self, source: AudioSource, options: PlaybackOptions) -> Result<PlaybackEnd> {
        if let Some(volume) = options.volume {
            validate_volume(volume)?;
        }
        let (_lease, mut signals) = self.start(options.volume);
        let _turn = self.0.turn.lock().await;
        if signals.borrow().stopped {
            return Ok(PlaybackEnd::Stopped);
        }
        let mut active = Playing {
            player: &self.0,
            unfinished: true,
        };
        let result = match PcmReader::open(source, &options.ffmpeg) {
            Ok(reader) => {
                let _ = self.0.events.send(PlaybackEvent::Started);
                pump(&self.0.track, reader, &mut signals).await
            }
            Err(error) => Err(error),
        };
        active.unfinished = false;
        let event = match &result {
            Ok(end) => PlaybackEvent::Finished(*end),
            Err(error) => PlaybackEvent::Failed(error.to_string()),
        };
        let _ = self.0.events.send(event);
        result
    }

    fn start(&self, volume: Option<f32>) -> (Lease<'_, T>, watch::Receiver<Control>) {
        let mut state = self.0.state.lock().expect("player lock poisoned");
        if let Some(active) = &state.active {
            active.signals.send_modify(|control| control.stopped = true);
        }
        let id = Arc::new(());
        let (signals, receiver) = watch::channel(Control {
            paused: false,
            stopped: false,
            volume: volume.unwrap_or(state.volume),
        });
        state.active = Some(TrackControl {
            id: id.clone(),
            signals,
        });
        (
            Lease {
                player: &self.0,
                id,
            },
            receiver,
        )
    }
}

impl<T> Drop for Lease<'_, T> {
    fn drop(&mut self) {
        let mut state = self.player.state.lock().expect("player lock poisoned");
        if state
            .active
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(&active.id, &self.id))
        {
            state.active = None;
        }
    }
}

impl<T: PcmTrack> Drop for Playing<'_, T> {
    fn drop(&mut self) {
        self.player.track.clear();
        if self.unfinished {
            let _ = self
                .player
                .events
                .send(PlaybackEvent::Finished(PlaybackEnd::Stopped));
        }
    }
}

async fn pump<T: PcmTrack>(
    track: &T,
    mut reader: PcmReader,
    signals: &mut watch::Receiver<Control>,
) -> Result<PlaybackEnd> {
    let mut deadline = Instant::now();
    let mut queued = None;
    loop {
        let control = *signals.borrow_and_update();
        if control.stopped {
            return Ok(PlaybackEnd::Stopped);
        }
        if control.paused {
            signals
                .changed()
                .await
                .map_err(|_| Error::GatewayDisconnected)?;
            deadline = Instant::now();
            continue;
        }
        if queued.is_none() {
            tokio::select! {
                biased;
                changed = signals.changed() => {
                    changed.map_err(|_| Error::GatewayDisconnected)?;
                    continue;
                }
                frame = reader.next_frame() => {
                    let Some(frame) = frame? else { return Ok(PlaybackEnd::Completed) };
                    queued = Some(frame);
                }
            }
        }
        tokio::select! {
            biased;
            changed = signals.changed() => {
                changed.map_err(|_| Error::GatewayDisconnected)?;
            }
            _ = sleep_until(deadline) => {
                let mut samples = queued.take().expect("queued PCM frame");
                if control.volume != 1.0 {
                    scale_volume_in_place(&mut samples, control.volume);
                }
                track.write_frame(&samples).await?;
                deadline = (deadline + FRAME_INTERVAL).max(Instant::now());
            }
        }
    }
}

pub(super) fn validate_volume(volume: f32) -> Result<()> {
    if (MIN_VOLUME..=MAX_VOLUME).contains(&volume) {
        Ok(())
    } else {
        Err(Error::Configuration(
            "Micup audio volume must be between 0 and 2",
        ))
    }
}
