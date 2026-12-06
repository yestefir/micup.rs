use crate::{
    Error, Result,
    model::Patch,
    rest::{Method, RestClient, id},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StageBoardStyle {
    Neon,
    Tahta,
    Sade,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum StageHostCharacter {
    #[serde(rename = "ithp-gunluk")]
    Gunluk,
    #[serde(rename = "ithp-ceketli")]
    Ceketli,
    #[serde(rename = "ithp-gozluk")]
    Gozluk,
    #[serde(rename = "ithp-kulaklik")]
    Kulaklik,
    #[serde(rename = "ithp-rahat")]
    Rahat,
    #[serde(rename = "ithp-sapkali")]
    Sapkali,
    #[serde(rename = "ithp-sehirli")]
    Sehirli,
    #[serde(rename = "ithp-yazlik")]
    Yazlik,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StageScore {
    pub name: String,
    pub value: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StageBoard {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<StageBoardStyle>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub title: Patch<String>,
    #[serde(skip_serializing_if = "Patch::is_unset")]
    pub text: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scores: Option<Vec<StageScore>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum StageTvInput {
    Board(StageBoard),
    Video {
        url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        position_ms: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        paused: Option<bool>,
    },
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct StageHostInput {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<StageHostCharacter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shirt: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct VoiceRoomStageInput {
    pub tv: Option<StageTvInput>,
    pub host: Option<StageHostInput>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_seconds: Option<u16>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct VoiceRoomStage {
    pub v: u64,
    pub bot: StageBot,
    pub written_at: u64,
    pub expires_at: u64,
    pub tv: Option<StageTv>,
    pub host: Option<StageHost>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StageBot {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum StageTv {
    Board {
        style: StageBoardStyle,
        title: String,
        text: String,
        accent: Option<u32>,
        scores: Vec<StageScore>,
        buttons: Option<StageButtons>,
    },
    Video {
        video_id: String,
        started_at: u64,
        paused_at: Option<u64>,
    },
}

#[derive(Clone, Debug, Deserialize)]
pub struct StageButtons {
    pub message_id: String,
    pub items: Vec<StageButton>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct StageButton {
    pub custom_id: String,
    pub label: String,
    pub style: u8,
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct StageHost {
    pub character: StageHostCharacter,
    pub shirt: u32,
}

#[derive(Clone, Debug)]
pub enum StageEffect {
    Confetti,
    Spotlight { user_id: String },
    Wave,
    Dance,
    Jump,
    Emoji(String),
}

impl RestClient {
    pub async fn voice_room_stage(&self, channel: &str) -> Result<Option<VoiceRoomStage>> {
        #[derive(Deserialize)]
        struct StageResponse {
            stage: Option<VoiceRoomStage>,
        }
        let result: StageResponse = self
            .request(
                Method::GET,
                &["channels", id(channel)?, "voice-room", "stage"],
                &[],
                None,
            )
            .await?;
        Ok(result.stage)
    }

    pub async fn set_voice_room_stage(
        &self,
        channel: &str,
        stage: &VoiceRoomStageInput,
    ) -> Result<VoiceRoomStage> {
        stage.validate()?;
        self.request(
            Method::PUT,
            &["channels", id(channel)?, "voice-room", "stage"],
            &[],
            Some(&json!(stage)),
        )
        .await
    }

    pub async fn clear_voice_room_stage(&self, channel: &str) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["channels", id(channel)?, "voice-room", "stage"],
            None,
            None,
        )
        .await
    }

    pub async fn voice_room_stage_effect(&self, channel: &str, effect: &StageEffect) -> Result<()> {
        self.audited_empty(
            Method::POST,
            &["channels", id(channel)?, "voice-room", "stage", "effects"],
            Some(&effect.payload()?),
            None,
        )
        .await
    }
}

impl VoiceRoomStageInput {
    fn validate(&self) -> Result<()> {
        if self
            .ttl_seconds
            .is_some_and(|seconds| !(60..=21_600).contains(&seconds))
        {
            return Err(Error::Configuration(
                "Micup stage TTL must be 60 to 21600 seconds",
            ));
        }
        if self
            .host
            .and_then(|host| host.shirt)
            .is_some_and(|color| color > 0xFF_FF_FF)
        {
            return Err(Error::Configuration(
                "Micup stage host shirt must be an RGB color",
            ));
        }
        match &self.tv {
            Some(StageTvInput::Board(board)) => board.validate(),
            Some(StageTvInput::Video {
                url, position_ms, ..
            }) if url.is_empty()
                || url.encode_utf16().count() > 2048
                || position_ms.is_some_and(|position| position > 86_400_000) =>
            {
                Err(Error::Configuration("invalid Micup stage video"))
            }
            _ => Ok(()),
        }
    }
}

impl StageBoard {
    fn validate(&self) -> Result<()> {
        for (text, length, lines) in [(&self.title, 60, 1), (&self.text, 280, 4)] {
            if matches!(text, Patch::Set(text) if !plain(text, length, lines)) {
                return Err(Error::Configuration("invalid Micup stage board text"));
            }
        }
        if self.accent.is_some_and(|color| color > 0xFF_FF_FF) {
            return Err(Error::Configuration(
                "Micup stage board accent must be an RGB color",
            ));
        }
        if let Some(message) = &self.message_id {
            id(message)?;
        }
        if let Some(scores) = &self.scores {
            if scores.len() > 10 {
                return Err(Error::Configuration("too many Micup stage scores"));
            }
            for score in scores {
                if score.name.is_empty()
                    || !plain(&score.name, 32, 1)
                    || score.value.unsigned_abs() > 1_000_000_000
                {
                    return Err(Error::Configuration("invalid Micup stage score"));
                }
                if let Some(user) = &score.user_id {
                    id(user)?;
                }
            }
        }
        Ok(())
    }
}

impl StageEffect {
    fn payload(&self) -> Result<Value> {
        Ok(match self {
            Self::Confetti => json!({"type":"confetti"}),
            Self::Spotlight { user_id } => json!({"type":"spotlight","user_id":id(user_id)?}),
            Self::Wave => json!({"type":"host_emote","emote":"wave"}),
            Self::Dance => json!({"type":"host_emote","emote":"dance"}),
            Self::Jump => json!({"type":"host_emote","emote":"jump"}),
            Self::Emoji(emoji) => {
                if emoji.is_empty() || !plain(emoji, 16, 1) {
                    return Err(Error::Configuration("invalid Micup stage emoji"));
                }
                json!({"type":"host_emote","emote":"emoji","emoji":emoji})
            }
        })
    }
}

fn plain(value: &str, max: usize, lines: usize) -> bool {
    value.chars().count() <= max
        && value.split('\n').count() <= lines
        && !value.chars().any(|character| {
            matches!(character as u32, 0x00..=0x08 | 0x0b..=0x1f | 0x7f..=0x9f
            | 0x2028..=0x2029 | 0x200e..=0x200f | 0x061c | 0x202a..=0x202e
            | 0x2066..=0x2069 | 0x200b | 0x2060 | 0xfeff)
        })
}
