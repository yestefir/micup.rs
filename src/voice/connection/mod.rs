mod lifecycle;

use super::{
    AudioSource, PlaybackEnd, PlaybackOptions, Player, VoiceRoom, VoiceTrackOptions,
    player::validate_volume,
};
use crate::{
    Error, Result,
    gateway::{GatewaySender, Session, VoiceGrant, VoiceJoinOptions},
    model::Permissions,
};
use std::sync::{Arc, Mutex as SyncMutex};
use tokio::{
    runtime::Handle,
    sync::{Mutex, broadcast},
};

#[derive(Clone, Debug)]
pub struct VoiceConnectionOptions {
    pub join: VoiceJoinOptions,
    pub track: VoiceTrackOptions,
    pub volume: f32,
}

impl Default for VoiceConnectionOptions {
    fn default() -> Self {
        Self {
            join: VoiceJoinOptions::default(),
            track: VoiceTrackOptions::default(),
            volume: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceStatus {
    Connecting,
    Ready,
    Reconnecting,
    Disconnected,
}

#[derive(Clone, Debug)]
pub enum VoiceConnectionEvent {
    Status(VoiceStatus),
    MemberJoined(String),
    MemberLeft(String),
    Empty { channel_id: String },
    Error(String),
}

/// Owns a Micup voice membership, a LiveKit room, and its player.
#[derive(Clone)]
pub struct VoiceConnection(Arc<ConnectionInner>);

struct ConnectionInner {
    gateway: GatewaySender,
    guild_id: String,
    options: VoiceTrackOptions,
    active: Mutex<Option<Active>>,
    operation: Mutex<()>,
    status: SyncMutex<VoiceStatus>,
    volume: SyncMutex<f32>,
    events: broadcast::Sender<VoiceConnectionEvent>,
    runtime: Handle,
}

struct Active {
    grant: VoiceGrant,
    room: VoiceRoom,
    player: Player,
}

impl VoiceConnection {
    pub async fn connect(
        session: &Session,
        guild: &str,
        channel: &str,
        options: VoiceConnectionOptions,
    ) -> Result<Self> {
        validate_volume(options.volume)?;
        if session
            .state()
            .bot_permissions(guild, Some(channel))
            .is_some_and(|permissions| !permissions.contains(Permissions::SPEAK))
        {
            return Err(Error::VoicePermission);
        }
        let gateway = session.sender()?;
        let gateway_events = session.voice_events();
        let grant = gateway.join_voice(guild, channel, options.join).await?;
        let inner = Arc::new(ConnectionInner {
            gateway,
            guild_id: guild.into(),
            options: options.track,
            active: Mutex::new(None),
            operation: Mutex::new(()),
            status: SyncMutex::new(VoiceStatus::Connecting),
            volume: SyncMutex::new(options.volume),
            events: broadcast::channel(64).0,
            runtime: Handle::current(),
        });
        inner.attach(grant).await?;
        inner.watch_gateway(gateway_events);
        Ok(Self(inner))
    }

    pub fn events(&self) -> broadcast::Receiver<VoiceConnectionEvent> {
        self.0.events.subscribe()
    }

    pub fn status(&self) -> VoiceStatus {
        *self.0.status.lock().expect("voice status lock poisoned")
    }

    pub fn guild_id(&self) -> &str {
        &self.0.guild_id
    }

    pub async fn channel_id(&self) -> Option<String> {
        self.0
            .active
            .lock()
            .await
            .as_ref()
            .map(|active| active.grant.channel_id.clone())
    }

    pub async fn connection_id(&self) -> Option<String> {
        self.0
            .active
            .lock()
            .await
            .as_ref()
            .map(|active| active.grant.connection_id.clone())
    }

    pub async fn member_count(&self) -> usize {
        self.0
            .active
            .lock()
            .await
            .as_ref()
            .map_or(0, |active| active.room.member_count())
    }

    pub async fn player(&self) -> Result<Player> {
        if self.status() != VoiceStatus::Ready {
            return Err(Error::VoiceNotConnected);
        }
        self.0
            .active
            .lock()
            .await
            .as_ref()
            .map(|active| active.player.clone())
            .ok_or(Error::VoiceNotConnected)
    }

    pub async fn play(&self, source: AudioSource, options: PlaybackOptions) -> Result<PlaybackEnd> {
        self.player().await?.play(source, options).await
    }

    pub async fn pause(&self) -> Result<()> {
        self.player().await?.pause();
        Ok(())
    }

    pub async fn resume(&self) -> Result<()> {
        self.player().await?.resume();
        Ok(())
    }

    pub async fn stop(&self) -> Result<()> {
        self.player().await?.stop();
        Ok(())
    }

    pub fn volume(&self) -> f32 {
        *self.0.volume.lock().expect("voice volume lock poisoned")
    }

    pub async fn set_volume(&self, volume: f32) -> Result<()> {
        validate_volume(volume)?;
        let active = self.0.active.lock().await;
        *self.0.volume.lock().expect("voice volume lock poisoned") = volume;
        if let Some(active) = active.as_ref() {
            active.player.set_volume(volume)?;
        }
        Ok(())
    }

    /// Replaces the LiveKit room with the latest grant for this membership.
    pub async fn regrant(&self, grant: VoiceGrant) -> Result<()> {
        self.0.rotate(grant).await
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.0.disconnect(None).await
    }
}
