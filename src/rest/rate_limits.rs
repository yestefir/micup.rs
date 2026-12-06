use super::{Method, is_id};
use crate::window::Window;
use reqwest::header::HeaderMap;
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Duration,
};
use time::{OffsetDateTime, format_description::well_known::Rfc2822};
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
    time::{Instant, sleep_until},
};

pub(super) struct RateLimits {
    global: Option<Instant>,
    pacing: Window,
    routes: HashMap<String, String>,
    blocked: HashMap<String, Instant>,
    gates: HashMap<String, Weak<Mutex<()>>>,
}

impl Default for RateLimits {
    fn default() -> Self {
        Self {
            global: None,
            pacing: Window::new(45, Duration::from_secs(1)),
            routes: HashMap::new(),
            blocked: HashMap::new(),
            gates: HashMap::new(),
        }
    }
}

impl RateLimits {
    fn key<'a>(&'a self, route: &'a str) -> &'a str {
        self.routes.get(route).map_or(route, String::as_str)
    }

    fn gate(&mut self, key: &str) -> Arc<Mutex<()>> {
        if let Some(gate) = self.gates.get(key).and_then(Weak::upgrade) {
            return gate;
        }
        if self.gates.len() >= 4096 {
            self.gates.retain(|_, gate| gate.strong_count() != 0);
        }
        let gate = Arc::new(Mutex::new(()));
        self.gates.insert(key.to_owned(), Arc::downgrade(&gate));
        gate
    }

    fn deadline(&mut self, route: &str, paced: bool, now: Instant) -> Option<Instant> {
        [
            self.global,
            paced.then(|| self.pacing.available(now)),
            self.blocked.get(route).copied(),
            self.routes
                .get(route)
                .and_then(|bucket| self.blocked.get(bucket))
                .copied(),
        ]
        .into_iter()
        .flatten()
        .max()
    }

    pub(super) fn block(&mut self, route: &str, delay: Duration, global: bool) {
        let now = Instant::now();
        let until = now + delay;
        if global {
            self.global = Some(self.global.map_or(until, |old| old.max(until)));
            return;
        }
        self.blocked.retain(|_, deadline| *deadline > now);
        let key = self.key(route).to_owned();
        self.blocked
            .entry(key)
            .and_modify(|old| *old = (*old).max(until))
            .or_insert(until);
    }

    pub(super) fn learn(&mut self, route: &str, major: &str, headers: &HeaderMap) {
        if let Some(bucket) = header(headers, "x-ratelimit-bucket") {
            let bucket = format!("bucket:{major}:{bucket}");
            let prior = self.key(route);
            if self.gates.get(&bucket).and_then(Weak::upgrade).is_none()
                && let Some(gate) = self.gates.get(prior).cloned()
            {
                self.gates.insert(bucket.clone(), gate);
            }
            if self.routes.len() >= 4096 && !self.routes.contains_key(route) {
                let now = Instant::now();
                self.routes.retain(|_, key| {
                    self.blocked
                        .get(key)
                        .is_some_and(|deadline| *deadline > now)
                });
            }
            if self.routes.len() < 4096 || self.routes.contains_key(route) {
                self.routes.insert(route.to_owned(), bucket);
            }
        }
        if header(headers, "x-ratelimit-remaining") == Some("0")
            && let Some(delay) = header(headers, "x-ratelimit-reset-after").and_then(seconds)
        {
            self.block(route, delay, false);
        }
    }
}

/// Holds only the route's gate during I/O. The shared state lock protects
/// admission and header updates and is released before sleeping or sending.
pub(super) async fn acquire(
    limits: &Mutex<RateLimits>,
    route: &str,
    paced: bool,
) -> OwnedMutexGuard<()> {
    loop {
        let (key, gate) = {
            let mut limits = limits.lock().await;
            let key = limits.key(route).to_owned();
            let gate = limits.gate(&key);
            (key, gate)
        };
        let permit = gate.lock_owned().await;
        loop {
            let mut limits = limits.lock().await;
            if limits.key(route) != key {
                break;
            }
            let now = Instant::now();
            match limits
                .deadline(route, paced, now)
                .filter(|until| *until > now)
            {
                Some(until) => {
                    drop(limits);
                    sleep_until(until).await;
                }
                None => {
                    if paced {
                        limits.pacing.record(now);
                    }
                    return permit;
                }
            }
        }
    }
}

pub(super) fn route_key(method: &Method, path: &[&str]) -> (String, String) {
    let major = match path {
        [resource @ ("channels" | "guilds" | "webhooks"), id, ..] if is_id(id) => {
            format!("{resource}/{id}")
        }
        _ => String::new(),
    };
    let mut key = method.to_string();
    for (index, part) in path.iter().copied().enumerate() {
        let normalized = match (index, path[0]) {
            (1, "channels" | "guilds" | "webhooks") => part,
            (2, "webhooks" | "interactions") => "{token}",
            _ if index > 0 && path[index - 1] == "reactions" => "{emoji}",
            _ if is_id(part) => "{id}",
            _ => part,
        };
        key.push('/');
        key.push_str(normalized);
    }
    (key, major)
}

pub(super) fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

pub(super) fn seconds(value: &str) -> Option<Duration> {
    duration(value.parse().ok()?)
}

pub(super) fn retry_after(value: &str) -> Option<Duration> {
    seconds(value).or_else(|| {
        let until = OffsetDateTime::parse(value, &Rfc2822).ok()?;
        let remaining =
            until.unix_timestamp_nanos() - OffsetDateTime::now_utc().unix_timestamp_nanos();
        duration(remaining as f64 / 1_000_000_000.0)
    })
}

pub(super) fn duration(value: f64) -> Option<Duration> {
    (value.is_finite() && value > 0.0).then(|| Duration::from_secs_f64(value.min(2_147_483.647)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_a_burst_then_enforces_the_authenticated_window() {
        let mut limits = RateLimits::default();
        let now = Instant::now();
        for _ in 0..45 {
            assert_eq!(limits.deadline("get", true, now), Some(now));
            limits.pacing.record(now);
        }
        assert_eq!(
            limits.deadline("get", true, now),
            Some(now + Duration::from_secs(1))
        );
        assert_eq!(limits.deadline("callback", false, now), None);
        let next = now + Duration::from_secs(1);
        assert_eq!(limits.deadline("get", true, next), Some(next));
    }

    #[test]
    fn parses_retry_after_seconds_and_http_dates() {
        assert_eq!(seconds("0.25"), Some(Duration::from_millis(250)));
        let future = OffsetDateTime::now_utc() + time::Duration::seconds(5);
        let http_date = future.format(&Rfc2822).unwrap().replace("+0000", "GMT");
        let delay = retry_after(&http_date).unwrap();
        assert!(delay >= Duration::from_secs(1));
        assert!(delay <= Duration::from_secs(5));
        assert_eq!(retry_after("Thu, 01 Jan 1970 00:00:00 GMT"), None);
    }
}
