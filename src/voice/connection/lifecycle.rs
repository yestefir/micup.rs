use super::{Active, ConnectionInner, VoiceConnectionEvent, VoiceStatus};
use crate::{
    Error, Result,
    gateway::{VoiceEvent, VoiceGrant},
    voice::{Player, VoiceRoom, VoiceRoomEvent},
};
use std::sync::Arc;
use tokio::sync::broadcast;

struct GrantGuard<'a> {
    connection: &'a ConnectionInner,
    grant: &'a VoiceGrant,
    armed: bool,
}

impl Drop for GrantGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let gateway = self.connection.gateway.clone();
            let grant = self.grant.clone();
            self.connection.runtime.spawn(async move {
                let _ = leave_grant(&gateway, &grant).await;
            });
        }
    }
}

impl ConnectionInner {
    pub(super) async fn attach(self: &Arc<Self>, grant: VoiceGrant) -> Result<()> {
        let mut guard = GrantGuard {
            connection: self,
            grant: &grant,
            armed: true,
        };
        let result = self.open(&grant).await;
        let (room, player) = match result {
            Ok(opened) => opened,
            Err(error) => {
                let _ = leave_grant(&self.gateway, &grant).await;
                guard.armed = false;
                self.set_status(VoiceStatus::Disconnected);
                return Err(error);
            }
        };
        let notices = room.events();
        if !room.is_connected() {
            let _ = room.close().await;
            let _ = leave_grant(&self.gateway, &grant).await;
            guard.armed = false;
            self.set_status(VoiceStatus::Disconnected);
            return Err(Error::VoiceNotConnected);
        }
        {
            let mut active = self.active.lock().await;
            player.set_volume(*self.volume.lock().expect("voice volume lock poisoned"))?;
            *active = Some(Active {
                grant: grant.clone(),
                room: room.clone(),
                player,
            });
        }
        guard.armed = false;
        drop(guard);
        self.set_status(VoiceStatus::Ready);
        self.watch_room(grant, notices);
        Ok(())
    }

    async fn open(&self, grant: &VoiceGrant) -> Result<(VoiceRoom, Player)> {
        let room = VoiceRoom::connect(grant).await?;
        let track = match room.open_track(self.options.clone()).await {
            Ok(track) => track,
            Err(error) => {
                let _ = room.close().await;
                return Err(error);
            }
        };
        if self.gateway.voice_grant(&grant.guild_id).as_ref() != Some(grant) {
            let _ = room.close().await;
            return Err(Error::VoiceGrant);
        }
        Ok((room, Player::new(track)))
    }

    pub(super) async fn rotate(self: &Arc<Self>, grant: VoiceGrant) -> Result<()> {
        let _operation = self.operation.lock().await;
        if grant.guild_id != self.guild_id
            || self.gateway.voice_grant(&self.guild_id).as_ref() != Some(&grant)
        {
            return Err(Error::VoiceGrant);
        }
        let previous = {
            let mut active = self.active.lock().await;
            let previous = active.as_ref().ok_or(Error::VoiceNotConnected)?;
            if previous.grant == grant {
                return Ok(());
            }
            active.take().expect("active voice membership")
        };
        self.set_status(VoiceStatus::Reconnecting);
        let mut guard = GrantGuard {
            connection: self,
            grant: &grant,
            armed: true,
        };
        previous.player.stop();
        let _ = previous.room.close().await;
        guard.armed = false;
        drop(guard);
        self.attach(grant).await
    }

    pub(super) async fn disconnect(&self, expected: Option<&VoiceGrant>) -> Result<()> {
        let _operation = self.operation.lock().await;
        let previous = {
            let mut active = self.active.lock().await;
            if expected.is_some_and(|grant| {
                active
                    .as_ref()
                    .is_none_or(|current| &current.grant != grant)
            }) {
                return Ok(());
            }
            active.take()
        };
        let Some(previous) = previous else {
            return Ok(());
        };
        self.set_status(VoiceStatus::Disconnected);
        self.cleanup(previous).await
    }

    async fn cleanup(&self, active: Active) -> Result<()> {
        active.player.stop();
        let closed = active.room.close().await;
        let left = leave_grant(&self.gateway, &active.grant).await;
        closed.and(left)
    }

    pub(super) fn watch_gateway(self: &Arc<Self>, mut incoming: broadcast::Receiver<VoiceEvent>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            loop {
                let next = incoming.recv().await;
                let Some(connection) = weak.upgrade() else {
                    return;
                };
                let result = match next {
                    Ok(VoiceEvent::GrantRotated { grant, .. })
                        if grant.guild_id == connection.guild_id =>
                    {
                        connection.rotate(grant).await
                    }
                    Ok(VoiceEvent::Lost {
                        guild_id,
                        connection_id,
                        ..
                    }) if guild_id == connection.guild_id => {
                        let old = connection
                            .active
                            .lock()
                            .await
                            .as_ref()
                            .filter(|active| active.grant.connection_id == connection_id)
                            .map(|active| active.grant.clone());
                        if let Some(old) = old {
                            connection.disconnect(Some(&old)).await
                        } else {
                            Ok(())
                        }
                    }
                    Ok(VoiceEvent::Empty {
                        guild_id,
                        channel_id,
                    }) if guild_id == connection.guild_id => {
                        let _ = connection
                            .events
                            .send(VoiceConnectionEvent::Empty { channel_id });
                        Ok(())
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        match connection.gateway.voice_grant(&connection.guild_id) {
                            Some(grant) => connection.rotate(grant).await,
                            None => connection.disconnect(None).await,
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => {
                        let _ = connection.disconnect(None).await;
                        return;
                    }
                    _ => continue,
                };
                if let Err(error) = result {
                    let _ = connection
                        .events
                        .send(VoiceConnectionEvent::Error(error.to_string()));
                }
            }
        });
    }

    fn watch_room(
        self: &Arc<Self>,
        grant: VoiceGrant,
        mut notices: broadcast::Receiver<VoiceRoomEvent>,
    ) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            loop {
                let notice = notices.recv().await;
                let Some(connection) = weak.upgrade() else {
                    return;
                };
                let active = connection.active.lock().await;
                if active.as_ref().is_none_or(|active| active.grant != grant) {
                    return;
                }
                let event = match notice {
                    Ok(VoiceRoomEvent::Reconnecting) => {
                        connection.set_status(VoiceStatus::Reconnecting);
                        continue;
                    }
                    Ok(VoiceRoomEvent::Reconnected) => {
                        connection.set_status(VoiceStatus::Ready);
                        continue;
                    }
                    Ok(VoiceRoomEvent::MemberJoined(identity)) => {
                        VoiceConnectionEvent::MemberJoined(identity)
                    }
                    Ok(VoiceRoomEvent::MemberLeft(identity)) => {
                        VoiceConnectionEvent::MemberLeft(identity)
                    }
                    Ok(VoiceRoomEvent::Disconnected) | Err(broadcast::error::RecvError::Closed) => {
                        drop(active);
                        let _ = connection.disconnect(Some(&grant)).await;
                        return;
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                };
                let _ = connection.events.send(event);
            }
        });
    }

    fn set_status(&self, status: VoiceStatus) {
        let mut current = self.status.lock().expect("voice status lock poisoned");
        if *current != status {
            *current = status;
            let _ = self.events.send(VoiceConnectionEvent::Status(status));
        }
    }
}

impl Drop for ConnectionInner {
    fn drop(&mut self) {
        if let Some(active) = self.active.get_mut().take() {
            active.player.stop();
            let sender = self.gateway.clone();
            self.runtime.spawn(async move {
                let _ = active.room.close().await;
                let _ = leave_grant(&sender, &active.grant).await;
            });
        }
    }
}

async fn leave_grant(gateway: &crate::gateway::GatewaySender, grant: &VoiceGrant) -> Result<()> {
    if gateway.voice_grant(&grant.guild_id).as_ref() == Some(grant) {
        gateway
            .leave_voice(&grant.guild_id, &grant.connection_id)
            .await
    } else {
        Ok(())
    }
}
