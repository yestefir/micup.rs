mod requests;

use super::{
    DEFAULT_IDENTIFY_INTERVAL, Event, GuildMemberInventory, Session, SessionOptions,
    session::DispatchObserver,
};
use crate::{
    Error, MicupClient, RestClient, Result,
    model::{CustomStatus, Presence, PresenceStatus, is_snowflake},
};
use std::{future::Future, time::Duration};

#[derive(Clone, Copy, Debug)]
pub struct Shard {
    pub id: u32,
    pub count: u32,
}

impl Default for Shard {
    fn default() -> Self {
        Self { id: 0, count: 1 }
    }
}

impl Shard {
    pub fn for_guild(guild_id: u64, count: u32) -> Option<u32> {
        (count != 0).then(|| ((guild_id >> 22) % u64::from(count)) as u32)
    }
}

#[derive(Clone, Debug)]
pub struct ShardManagerOptions {
    /// Total shard count for the account across all processes.
    pub shard_count: u32,
    /// Zero-based shard IDs owned by this process. `None` starts all shards.
    pub shard_ids: Option<Vec<u32>>,
    /// Minimum spacing between fresh IDENTIFY sends. The default is five seconds.
    pub identify_interval: Duration,
    /// Options shared by the managed sessions. Each session gets its own shard ID.
    pub session: SessionOptions,
}

impl Default for ShardManagerOptions {
    fn default() -> Self {
        Self {
            shard_count: 1,
            shard_ids: None,
            identify_interval: DEFAULT_IDENTIFY_INTERVAL,
            session: SessionOptions::default(),
        }
    }
}

pub struct ShardManager {
    count: u32,
    sessions: Vec<Session>,
    pub(super) rest: RestClient,
}

impl MicupClient {
    /// Creates sessions for all shards, applying the supplied options to each one.
    pub fn new_shard_manager(&self, count: u32, options: SessionOptions) -> Result<ShardManager> {
        self.new_shard_manager_with_options(ShardManagerOptions {
            shard_count: count,
            session: options,
            ..ShardManagerOptions::default()
        })
    }

    /// Creates the shard sessions owned by this process.
    pub fn new_shard_manager_with_options(
        &self,
        options: ShardManagerOptions,
    ) -> Result<ShardManager> {
        let ShardManagerOptions {
            shard_count: count,
            shard_ids,
            identify_interval,
            session,
        } = options;
        if count == 0 {
            return Err(Error::Configuration("invalid Micup shard count"));
        }
        if !(Duration::from_millis(1)..=Duration::from_millis(i32::MAX as u64))
            .contains(&identify_interval)
        {
            return Err(Error::Configuration(
                "invalid Micup shard IDENTIFY interval",
            ));
        }
        let mut ids = shard_ids.unwrap_or_else(|| (0..count).collect());
        ids.sort_unstable();
        if ids.is_empty()
            || ids.last().is_some_and(|id| *id >= count)
            || ids.windows(2).any(|pair| pair[0] == pair[1])
        {
            return Err(Error::Configuration(
                "Micup shard IDs must be unique and within the shard count",
            ));
        }
        let sessions = ids
            .into_iter()
            .map(|id| {
                self.new_session_at_interval(
                    SessionOptions {
                        shard: Shard { id, count },
                        ..session.clone()
                    },
                    identify_interval,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(ShardManager {
            count,
            sessions,
            rest: self.rest.clone(),
        })
    }
}

impl ShardManager {
    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    /// Returns the total shard count, including shards owned by other processes.
    pub fn shard_count(&self) -> u32 {
        self.count
    }

    pub fn is_ready(&self) -> bool {
        self.sessions.iter().all(Session::is_ready)
    }

    pub fn guild_count(&self) -> usize {
        self.sessions
            .iter()
            .map(|session| session.state().guild_count())
            .sum()
    }

    pub fn latency(&self) -> Option<Duration> {
        let (sum, count) = self
            .sessions
            .iter()
            .filter_map(Session::latency)
            .fold((Duration::ZERO, 0), |(sum, count), latency| {
                (sum.saturating_add(latency), count + 1)
            });
        sum.checked_div(count)
    }

    pub fn session(&self, id: u32) -> Option<&Session> {
        let index = self
            .sessions
            .binary_search_by_key(&id, |session| session.shard().id)
            .ok()?;
        self.sessions.get(index)
    }

    pub fn session_for_guild(&self, guild_id: u64) -> Option<&Session> {
        self.session(Shard::for_guild(guild_id, self.count)?)
    }

    /// Resolves the owner of a numeric guild ID and checks local shard ownership.
    pub fn for_guild(&self, guild_id: &str) -> Result<&Session> {
        let shard_id = guild_id
            .parse()
            .ok()
            .filter(|_| is_snowflake(guild_id))
            .and_then(|id| Shard::for_guild(id, self.count))
            .ok_or(Error::Configuration("invalid Micup guild ID"))?;
        self.session(shard_id)
            .ok_or(Error::ShardNotOwned { shard_id })
    }

    pub fn member_inventories(&self) -> Vec<GuildMemberInventory> {
        let mut inventories: Vec<_> = self
            .sessions
            .iter()
            .flat_map(Session::member_inventories)
            .collect();
        inventories.sort_unstable_by(|a, b| a.guild_id.cmp(&b.guild_id));
        inventories
    }

    pub fn update_presence(&self, presence: Presence) -> Result<()> {
        self.sessions
            .iter()
            .try_for_each(|session| session.update_presence(presence.clone()))
    }

    pub fn presence(&self) -> Presence {
        self.sessions[0].presence()
    }

    pub fn set_status(&self, status: PresenceStatus) -> Result<()> {
        self.sessions
            .iter()
            .try_for_each(|session| session.set_status(status))
    }

    pub fn set_custom_status(&self, status: Option<CustomStatus>) -> Result<()> {
        self.sessions
            .iter()
            .try_for_each(|session| session.set_custom_status(status.clone()))
    }

    /// Runs the owned shards until a fatal close or until the caller drops this future.
    pub async fn run<H, F>(&self, handle: H) -> Result<()>
    where
        H: Fn(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        self.run_observed(handle, None).await
    }

    pub(crate) async fn run_observed<H, F>(
        &self,
        handle: H,
        observer: Option<DispatchObserver<'_>>,
    ) -> Result<()>
    where
        H: Fn(Event) -> F,
        F: Future<Output = Result<()>>,
    {
        futures_util::future::try_join_all(
            self.sessions
                .iter()
                .map(|session| session.run_observed(&handle, observer)),
        )
        .await?;
        Ok(())
    }
}
