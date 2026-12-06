pub use reqwest::Method;

use crate::{
    ApiError, Error, Result,
    discovery::read_body,
    model::{Application, Command, CommandDefinition, Interaction, Message, MessageBody, User},
};
use reqwest::{
    StatusCode, Url,
    header::{HeaderMap, HeaderValue},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::{
    sync::Mutex,
    time::{Instant, sleep, sleep_until},
};

const MAX_ATTEMPTS: usize = 5;
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const GLOBAL_SPACING: Duration = Duration::from_millis(23);

#[derive(Clone)]
pub struct RestClient {
    http: reqwest::Client,
    api: Url,
    authorization: HeaderValue,
    limits: Arc<Mutex<RateLimits>>,
}

#[derive(Default)]
struct RateLimits {
    global: Option<Instant>,
    next_request: Option<Instant>,
    routes: HashMap<String, String>,
    blocked: HashMap<String, Instant>,
}

impl RateLimits {
    fn deadline(&self, route: &str) -> Option<Instant> {
        [
            self.global,
            self.next_request,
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

    fn block(&mut self, route: &str, delay: Duration, global: bool) {
        let now = Instant::now();
        let until = now + delay;
        if global {
            self.global = Some(self.global.map_or(until, |old| old.max(until)));
            return;
        }
        self.blocked.retain(|_, deadline| *deadline > now);
        let key = self.routes.get(route).map_or(route, String::as_str);
        self.blocked
            .entry(key.to_owned())
            .and_modify(|old| *old = (*old).max(until))
            .or_insert(until);
    }

    fn learn(&mut self, route: &str, major: &str, headers: &HeaderMap) {
        if let Some(bucket) = header(headers, "x-ratelimit-bucket") {
            let bucket = format!("bucket:{major}:{bucket}");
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

impl RestClient {
    pub(crate) fn new(http: reqwest::Client, api: Url, authorization: HeaderValue) -> Self {
        Self {
            http,
            api,
            authorization,
            limits: Arc::default(),
        }
    }

    pub async fn current_user(&self) -> Result<User> {
        self.request(Method::GET, &["users", "@me"], &[], None)
            .await
    }

    pub async fn current_application(&self) -> Result<Application> {
        self.request(Method::GET, &["applications", "@me"], &[], None)
            .await
    }

    pub async fn send_message(&self, channel_id: &str, body: &MessageBody) -> Result<Message> {
        self.request(
            Method::POST,
            &["channels", id(channel_id)?, "messages"],
            &[],
            Some(&json!(body)),
        )
        .await
    }

    pub async fn get_message(&self, channel_id: &str, message_id: &str) -> Result<Message> {
        self.request(
            Method::GET,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            &[],
            None,
        )
        .await
    }

    pub async fn edit_message(
        &self,
        channel_id: &str,
        message_id: &str,
        body: &MessageBody,
    ) -> Result<Message> {
        self.request(
            Method::PATCH,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            &[],
            Some(&json!(body)),
        )
        .await
    }

    pub async fn delete_message(&self, channel_id: &str, message_id: &str) -> Result<()> {
        self.request::<Value>(
            Method::DELETE,
            &["channels", id(channel_id)?, "messages", id(message_id)?],
            &[],
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn create_command(
        &self,
        application_id: &str,
        guild_id: Option<&str>,
        command: &CommandDefinition,
    ) -> Result<Command> {
        let mut path = vec!["applications", id(application_id)?];
        if let Some(guild_id) = guild_id {
            path.extend(["guilds", id(guild_id)?]);
        }
        path.push("commands");
        self.request(Method::POST, &path, &[], Some(&json!(command)))
            .await
    }

    pub async fn respond(&self, interaction: &Interaction, message: &MessageBody) -> Result<()> {
        self.interaction_callback(interaction, 4, Some(&json!(message)))
            .await
    }

    pub async fn defer(&self, interaction: &Interaction, ephemeral: bool) -> Result<()> {
        let data = ephemeral.then(|| json!({ "flags": 64 }));
        self.interaction_callback(interaction, 5, data.as_ref())
            .await
    }

    pub async fn follow_up(
        &self,
        interaction: &Interaction,
        message: &MessageBody,
    ) -> Result<Message> {
        self.request(
            Method::POST,
            &[
                "webhooks",
                id(&interaction.application_id)?,
                &interaction.token,
            ],
            &[],
            Some(&json!(message)),
        )
        .await
    }

    /// Sends a raw callback for a command, component, modal, or autocomplete interaction.
    pub async fn interaction_callback(
        &self,
        interaction: &Interaction,
        kind: u8,
        data: Option<&Value>,
    ) -> Result<()> {
        let mut body = json!({ "type": kind });
        if let Some(data) = data {
            body["data"] = data.clone();
        }
        self.request::<Value>(
            Method::POST,
            &[
                "interactions",
                id(&interaction.id)?,
                &interaction.token,
                "callback",
            ],
            &[],
            Some(&body),
        )
        .await
        .map(|_| ())
    }

    /// Sends JSON to the discovered API. Each path segment is encoded individually.
    /// Empty responses deserialize as JSON null, which can be read as `()`.
    pub async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &[&str],
        query: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<T> {
        let mut url = self.api.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|_| Error::Configuration("invalid API base URL"))?;
            if path.is_empty() || path.iter().any(|part| matches!(*part, "" | "." | "..")) {
                return Err(Error::Configuration("invalid API path segment"));
            }
            segments.pop_if_empty().extend(path.iter().copied());
        }
        let request = self
            .http
            .request(method.clone(), url)
            .query(query)
            .header(reqwest::header::AUTHORIZATION, self.authorization.clone());
        let request = match body {
            Some(body) => request.json(body),
            None => request,
        }
        .build()
        .map_err(Error::http)?;

        let (route, major) = route_key(&method, path);
        let repeatable = matches!(
            method,
            Method::GET | Method::HEAD | Method::PUT | Method::DELETE
        );
        for attempt in 0..MAX_ATTEMPTS {
            let mut limits = self.limits.lock().await;
            while let Some(until) = limits
                .deadline(&route)
                .filter(|until| *until > Instant::now())
            {
                drop(limits);
                sleep_until(until).await;
                limits = self.limits.lock().await;
            }
            limits.next_request = Some(Instant::now() + GLOBAL_SPACING);
            let response = self
                .http
                .execute(request.try_clone().expect("JSON body is buffered"))
                .await;
            let backoff = Duration::from_millis(500 << attempt);
            let remaining = attempt + 1 < MAX_ATTEMPTS;
            let response = match response {
                Ok(response) => response,
                Err(error) if !repeatable || !remaining => return Err(Error::http(error)),
                Err(_) => {
                    drop(limits);
                    sleep(backoff).await;
                    continue;
                }
            };
            let status = response.status();
            let headers = response.headers();
            limits.learn(&route, &major, headers);
            if status.is_success() {
                drop(limits);
                let bytes = read_body(response, 2 << 20).await?;
                return Ok(serde_json::from_slice(if bytes.is_empty() {
                    b"null"
                } else {
                    &bytes
                })?);
            }
            let retry_header = header(headers, "retry-after").and_then(seconds);
            let global_header = header(headers, "x-ratelimit-global") == Some("true");
            let rate_limited = status == StatusCode::TOO_MANY_REQUESTS;
            if rate_limited {
                limits.block(
                    &route,
                    retry_header.unwrap_or(GLOBAL_SPACING),
                    global_header,
                );
            }
            let mut held_limits = rate_limited.then_some(limits);
            let body: Value = read_body(response, 64 << 10)
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let retry_after = body["retry_after"]
                .as_f64()
                .and_then(duration)
                .or_else(|| body["retry_after"].as_str().and_then(seconds))
                .or(retry_header);
            let code = body["code"].as_str();
            let delay = if let Some(limits) = held_limits.as_mut() {
                let delay = retry_after.unwrap_or(backoff);
                limits.block(
                    &route,
                    delay,
                    global_header || body["global"].as_bool() == Some(true),
                );
                Some(delay)
            } else if status.is_server_error() && repeatable {
                Some(retry_after.unwrap_or(backoff).max(backoff))
            } else {
                None
            };
            drop(held_limits);
            if let Some(delay) = delay.filter(|delay| remaining && *delay <= MAX_RETRY_DELAY)
                && code != Some("SPAM_BLOCKED")
            {
                sleep(delay).await;
                continue;
            }
            return Err(Box::new(ApiError {
                status,
                code: code.map(str::to_owned),
                message: body["message"].as_str().map(str::to_owned),
                errors: body.get("errors").cloned(),
                retry_after,
            })
            .into());
        }
        unreachable!("the final attempt always returns")
    }
}

fn id(value: &str) -> Result<&str> {
    if is_id(value) {
        Ok(value)
    } else {
        Err(Error::Configuration("invalid Micup ID"))
    }
}

fn is_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn route_key(method: &Method, path: &[&str]) -> (String, String) {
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

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

fn seconds(value: &str) -> Option<Duration> {
    duration(value.parse().ok()?)
}

fn duration(value: f64) -> Option<Duration> {
    (value.is_finite() && value > 0.0).then(|| Duration::from_secs_f64(value.min(2_147_483.647)))
}
