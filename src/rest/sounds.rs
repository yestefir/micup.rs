use super::{Method, RestClient, guilds::name_length, id};
use crate::{Error, Result, gateway::GatewaySender};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::borrow::Cow;

const MAX_AUDIO_BYTES: usize = 512_000;

#[derive(Clone, Copy)]
pub enum SoundAudio<'a> {
    Bytes(&'a [u8]),
    Base64(&'a str),
}

#[derive(Clone, Copy)]
pub struct SoundboardSoundInput<'a> {
    pub name: &'a str,
    pub audio: SoundAudio<'a>,
    pub volume: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SoundboardSoundEdit<'a> {
    pub name: Option<&'a str>,
    pub volume: Option<f64>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SoundboardSound {
    pub id: String,
    pub guild_id: String,
    pub creator_id: String,
    pub name: String,
    pub asset_hash: String,
    pub extension: String,
    pub size_bytes: u64,
    pub duration_ms: u64,
    pub volume: f64,
    pub created_at: String,
    pub version: u64,
    pub url: String,
}

impl<'a> SoundAudio<'a> {
    pub fn encode(self) -> Result<Cow<'a, str>> {
        match self {
            Self::Bytes(bytes) if (1..=MAX_AUDIO_BYTES).contains(&bytes.len()) => {
                Ok(Cow::Owned(STANDARD.encode(bytes)))
            }
            Self::Base64(encoded)
                if (4..=MAX_AUDIO_BYTES.div_ceil(3) * 4).contains(&encoded.len()) =>
            {
                let bytes = STANDARD
                    .decode(encoded)
                    .map_err(|_| Error::Configuration("invalid base64 Micup audio"))?;
                if bytes.len() > MAX_AUDIO_BYTES {
                    return Err(Error::Configuration("Micup audio exceeds 512000 bytes"));
                }
                Ok(Cow::Borrowed(encoded))
            }
            _ => Err(Error::Configuration(
                "Micup audio must contain 1 to 512000 bytes",
            )),
        }
    }
}

impl RestClient {
    pub async fn list_soundboard_sounds(&self, guild: &str) -> Result<Vec<SoundboardSound>> {
        #[derive(Deserialize)]
        struct Sounds {
            sounds: Vec<SoundboardSound>,
        }
        let sounds: Sounds = self
            .request(
                Method::GET,
                &["guilds", id(guild)?, "soundboard-sounds"],
                &[],
                None,
            )
            .await?;
        Ok(sounds.sounds)
    }

    pub async fn create_soundboard_sound(
        &self,
        guild: &str,
        input: SoundboardSoundInput<'_>,
    ) -> Result<SoundboardSound> {
        let mut body = sound_fields(Some(input.name), input.volume)?;
        body["audio"] = json!(input.audio.encode()?);
        self.request(
            Method::POST,
            &["guilds", id(guild)?, "soundboard-sounds"],
            &[],
            Some(&body),
        )
        .await
    }

    pub async fn edit_soundboard_sound(
        &self,
        guild: &str,
        sound: &str,
        edit: SoundboardSoundEdit<'_>,
    ) -> Result<SoundboardSound> {
        let body = sound_fields(edit.name, edit.volume)?;
        self.request(
            Method::PATCH,
            &["guilds", id(guild)?, "soundboard-sounds", id(sound)?],
            &[],
            Some(&body),
        )
        .await
    }

    pub async fn delete_soundboard_sound(&self, guild: &str, sound: &str) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "soundboard-sounds", id(sound)?],
            None,
            None,
        )
        .await
    }

    pub async fn play_soundboard_sound(
        &self,
        channel: &str,
        sound: &str,
        session_id: &str,
        connection_id: &str,
    ) -> Result<()> {
        if [session_id, connection_id]
            .iter()
            .any(|value| !(1..=128).contains(&value.encode_utf16().count()))
        {
            return Err(Error::Configuration(
                "Micup soundboard needs valid session and connection IDs",
            ));
        }
        self.audited_empty(
            Method::POST,
            &[
                "channels",
                id(channel)?,
                "soundboard-sounds",
                id(sound)?,
                "play",
            ],
            Some(&json!({"session_id":session_id,"connection_id":connection_id})),
            None,
        )
        .await
    }

    pub async fn play_soundboard_in_voice(
        &self,
        gateway: &GatewaySender,
        guild: &str,
        sound: &str,
    ) -> Result<()> {
        let session_id = gateway.session_id().ok_or(Error::GatewayDisconnected)?;
        let grant = gateway.voice_grant(guild).ok_or(Error::VoiceNotConnected)?;
        self.play_soundboard_sound(&grant.channel_id, sound, session_id, &grant.connection_id)
            .await
    }

    pub async fn set_guild_notification_sound(
        &self,
        guild: &str,
        audio: SoundAudio<'_>,
        reason: Option<&str>,
    ) -> Result<()> {
        self.set_notification_sound("guilds", guild, audio, reason)
            .await
    }

    pub async fn clear_guild_notification_sound(
        &self,
        guild: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["guilds", id(guild)?, "notification-sound"],
            None,
            reason,
        )
        .await
    }

    pub async fn set_channel_notification_sound(
        &self,
        channel: &str,
        audio: SoundAudio<'_>,
        reason: Option<&str>,
    ) -> Result<()> {
        self.set_notification_sound("channels", channel, audio, reason)
            .await
    }

    pub async fn clear_channel_notification_sound(
        &self,
        channel: &str,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["channels", id(channel)?, "notification-sound"],
            None,
            reason,
        )
        .await
    }

    async fn set_notification_sound(
        &self,
        scope: &str,
        target: &str,
        audio: SoundAudio<'_>,
        reason: Option<&str>,
    ) -> Result<()> {
        self.audited_empty(
            Method::PUT,
            &[scope, id(target)?, "notification-sound"],
            Some(&json!({"audio":audio.encode()?})),
            reason,
        )
        .await
    }
}

fn sound_fields(name: Option<&str>, volume: Option<f64>) -> Result<Value> {
    if name.is_none() && volume.is_none()
        || name.is_some_and(|name| !name_length(name, 32))
        || volume.is_some_and(|volume| !(0.0..=1.0).contains(&volume))
    {
        return Err(Error::Configuration(
            "invalid Micup soundboard name or volume",
        ));
    }
    let mut body = json!({});
    if let Some(name) = name {
        body["name"] = json!(name);
    }
    if let Some(volume) = volume {
        body["volume"] = json!(volume);
    }
    Ok(body)
}
