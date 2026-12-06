use crate::{
    Error, Result,
    rest::{Method, RestClient, id, query_pairs},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{collections::HashSet, f64::consts::PI};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TournamentGame {
    Slap,
    ArmWrestle,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[repr(u8)]
#[serde(try_from = "u8", into = "u8")]
pub enum TournamentSize {
    Four = 4,
    Eight = 8,
    Sixteen = 16,
    ThirtyTwo = 32,
}

impl From<TournamentSize> for u8 {
    fn from(value: TournamentSize) -> Self {
        value as u8
    }
}

impl TryFrom<u8> for TournamentSize {
    type Error = &'static str;

    fn try_from(value: u8) -> std::result::Result<Self, Self::Error> {
        match value {
            4 => Ok(Self::Four),
            8 => Ok(Self::Eight),
            16 => Ok(Self::Sixteen),
            32 => Ok(Self::ThirtyTwo),
            _ => Err("Micup tournament size must be 4, 8, 16 or 32"),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum TournamentTable {
    Slot { slot: String },
    Floor { x: f64, z: f64, yaw: f64 },
}

#[derive(Clone, Debug, Serialize)]
pub struct TournamentInput {
    pub game: TournamentGame,
    pub size: TournamentSize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<TournamentTable>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TournamentStatus {
    Registration,
    Running,
    Ended,
    Canceled,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TournamentPhase {
    Call,
    Fight,
    Paused,
    Result,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TournamentMatch {
    pub a: String,
    pub b: Option<String>,
    pub w: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TournamentCurrentMatch {
    pub mid: String,
    pub r: u8,
    pub i: u8,
    pub a: String,
    pub b: String,
    pub phase: TournamentPhase,
    pub until: u64,
    pub t0: Option<u64>,
    pub te: Option<u64>,
    pub slot: Option<String>,
    pub present: Vec<u8>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RoomTournament {
    pub v: u64,
    pub id: String,
    pub ver: u64,
    pub game: TournamentGame,
    pub size: TournamentSize,
    pub status: TournamentStatus,
    pub entrants: Vec<String>,
    pub rounds: Vec<Vec<TournamentMatch>>,
    pub cur: Option<TournamentCurrentMatch>,
    pub champion: Option<String>,
    pub t: u64,
}

impl RestClient {
    pub async fn room_tournament(
        &self,
        channel: &str,
        connection_id: Option<&str>,
    ) -> Result<Option<RoomTournament>> {
        #[derive(Deserialize)]
        struct TournamentResponse {
            tournament: Option<RoomTournament>,
        }
        let query = query_pairs([("connection_id", connection_id)]);
        let result: TournamentResponse = self
            .request(
                Method::GET,
                &["channels", id(channel)?, "voice-room", "tournament"],
                &query,
                None,
            )
            .await?;
        Ok(result.tournament)
    }

    pub async fn open_room_tournament(
        &self,
        channel: &str,
        input: &TournamentInput,
    ) -> Result<RoomTournament> {
        match &input.table {
            Some(TournamentTable::Slot { slot }) if slot.is_empty() => {
                return Err(Error::Configuration("Micup tournament slot is empty"));
            }
            Some(TournamentTable::Floor { x, z, yaw })
                if !(-100.0..=100.0).contains(x)
                    || !(-100.0..=100.0).contains(z)
                    || !(-PI..=PI).contains(yaw) =>
            {
                return Err(Error::Configuration("invalid Micup tournament floor point"));
            }
            _ => {}
        }
        self.request(
            Method::POST,
            &["channels", id(channel)?, "voice-room", "tournament"],
            &[],
            Some(&json!(input)),
        )
        .await
    }

    pub async fn reorder_room_tournament(
        &self,
        channel: &str,
        version: u64,
        users: &[&str],
    ) -> Result<RoomTournament> {
        check_version(version)?;
        if !(2..=32).contains(&users.len()) {
            return Err(Error::Configuration(
                "Micup tournament order takes 2 to 32 distinct entrants",
            ));
        }
        let mut unique = HashSet::new();
        for user in users {
            if !unique.insert(id(user)?) {
                return Err(Error::Configuration(
                    "Micup tournament entrants must be distinct",
                ));
            }
        }
        self.request(
            Method::PUT,
            &[
                "channels",
                id(channel)?,
                "voice-room",
                "tournament",
                "order",
            ],
            &[],
            Some(&json!({"version":version,"user_ids":users})),
        )
        .await
    }

    pub async fn start_room_tournament(
        &self,
        channel: &str,
        version: u64,
    ) -> Result<RoomTournament> {
        check_version(version)?;
        self.request(
            Method::POST,
            &[
                "channels",
                id(channel)?,
                "voice-room",
                "tournament",
                "start",
            ],
            &[],
            Some(&json!({"version":version})),
        )
        .await
    }

    pub async fn cancel_room_tournament(&self, channel: &str) -> Result<()> {
        self.audited_empty(
            Method::DELETE,
            &["channels", id(channel)?, "voice-room", "tournament"],
            None,
            None,
        )
        .await
    }
}

fn check_version(version: u64) -> Result<()> {
    if version > 9_007_199_254_740_991 {
        Err(Error::Configuration(
            "Micup tournament version exceeds the safe integer range",
        ))
    } else {
        Ok(())
    }
}
