use crate::{ApiError, Error, Result};
use reqwest::{Method, StatusCode};
use std::{
    collections::{HashMap, hash_map::RandomState},
    hash::BuildHasher,
    time::Duration,
};
use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(60);
const MAX_ROUTES: usize = 1024;
const AUTH_LIMIT: u32 = 3;
const MAX_PERMISSION_LOGS: usize = 512;

#[derive(Default)]
pub(super) struct Rejections {
    hasher: RandomState,
    routes: HashMap<u64, Entry>,
    unauthorized: Option<Entry>,
    reported_permissions: HashMap<u64, Instant>,
}

struct Entry {
    since: Instant,
    count: u32,
    blocked_until: Option<Instant>,
    error: Option<ApiError>,
}

impl Entry {
    fn new(now: Instant) -> Self {
        Self {
            since: now,
            count: 0,
            blocked_until: None,
            error: None,
        }
    }

    fn record(&mut self, now: Instant, limit: u32, error: &ApiError) {
        if self.since + WINDOW <= now {
            *self = Self::new(now);
        }
        self.count = self.count.saturating_add(1);
        if self.count >= limit {
            self.blocked_until = Some(now + WINDOW);
            self.error = Some(error.clone());
        }
    }

    fn rejection(&self, now: Instant) -> Option<&ApiError> {
        self.error
            .as_ref()
            .filter(|_| self.blocked_until.is_some_and(|until| until > now))
    }
}

impl Rejections {
    /// Keeps route-specific failures distinct without storing token-bearing paths.
    pub fn key(&self, method: &Method, path: &str, authenticated: bool) -> u64 {
        self.hasher.hash_one((method, path, authenticated))
    }

    pub fn should_report_permission_denial(&mut self, key: u64) -> bool {
        let now = Instant::now();
        if self
            .reported_permissions
            .get(&key)
            .is_some_and(|last| *last + WINDOW > now)
        {
            return false;
        }
        if self.reported_permissions.len() >= MAX_PERMISSION_LOGS {
            self.reported_permissions.retain(|_, at| *at + WINDOW > now);
            if self.reported_permissions.len() >= MAX_PERMISSION_LOGS {
                return false;
            }
        }
        self.reported_permissions.insert(key, now);
        true
    }

    pub fn admit(&self, key: u64, authenticated: bool) -> Result<()> {
        let now = Instant::now();
        let unauthorized = self.unauthorized.as_ref().filter(|_| authenticated);
        let error = unauthorized
            .and_then(|entry| entry.rejection(now))
            .or_else(|| self.routes.get(&key)?.rejection(now));
        if let Some(error) = error {
            return Err(Error::Api(Box::new(error.clone())));
        }
        Ok(())
    }

    pub fn success(&mut self, key: u64, authenticated: bool) {
        self.routes.remove(&key);
        if authenticated
            && self
                .unauthorized
                .as_ref()
                .is_none_or(|entry| entry.rejection(Instant::now()).is_none())
        {
            self.unauthorized = None;
        }
    }

    pub fn record(&mut self, key: u64, authenticated: bool, limit: u32, error: &ApiError) {
        let now = Instant::now();
        if error.status == StatusCode::UNAUTHORIZED && authenticated {
            self.unauthorized
                .get_or_insert_with(|| Entry::new(now))
                .record(now, AUTH_LIMIT, error);
        }
        if self.routes.len() >= MAX_ROUTES && !self.routes.contains_key(&key) {
            self.routes
                .retain(|_, entry| entry.since + WINDOW > now || entry.rejection(now).is_some());
            if self.routes.len() >= MAX_ROUTES
                && let Some(oldest) = self
                    .routes
                    .iter()
                    .min_by_key(|(_, entry)| entry.since)
                    .map(|(key, _)| *key)
            {
                self.routes.remove(&oldest);
            }
        }
        self.routes
            .entry(key)
            .or_insert_with(|| Entry::new(now))
            .record(now, limit, error);
    }
}

pub(super) fn guarded_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
    )
}
