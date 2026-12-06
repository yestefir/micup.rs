use super::{RequestOptions, RestClient};
use crate::{
    ApiError, ClientLog, Error, PermissionDenial, Result,
    discovery::read_body,
    rest::{
        Method, is_id,
        rate_limits::{acquire, duration, header, retry_after, route_key},
        rejections::guarded_status,
    },
};
use reqwest::StatusCode;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::time::Duration;
use tokio::time::sleep;

const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const UNKNOWN_RETRY_DELAY: Duration = Duration::from_millis(23);

impl RestClient {
    pub(in crate::rest) async fn request_payload<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &[&str],
        options: RequestOptions<'_>,
        prepare: impl Fn(reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder>,
    ) -> Result<T> {
        if !matches!(
            method,
            Method::GET
                | Method::HEAD
                | Method::POST
                | Method::PUT
                | Method::PATCH
                | Method::DELETE
        ) {
            return Err(Error::Configuration("unsupported Micup REST method"));
        }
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
        let reason = options.audit_reason.map(audit_reason).transpose()?;
        let (route, major) = route_key(&method, path);
        let paced = !options.anonymous
            && !matches!(path, ["webhooks", webhook, _, ..] if is_id(webhook))
            && !matches!(path, ["interactions", interaction, _, "callback"] if is_id(interaction));
        let repeatable = options.idempotent
            || matches!(
                method,
                Method::GET | Method::HEAD | Method::PUT | Method::DELETE
            );
        let authenticated = !options.anonymous;
        let rejection_limit = self.options.rejected_request_limit;
        let request_key = if rejection_limit == 0 && self.logger.is_none() {
            None
        } else {
            let guard = self.rejections.lock().await;
            let key = guard.key(&method, url.path(), authenticated);
            if rejection_limit != 0 {
                guard.admit(key, authenticated)?;
            }
            Some(key)
        };
        let rejection_key = request_key.filter(|_| rejection_limit != 0);
        for attempt in 0..self.options.max_attempts {
            let mut builder = self
                .http
                .request(method.clone(), url.clone())
                .query(options.query);
            if !options.anonymous {
                builder =
                    builder.header(reqwest::header::AUTHORIZATION, self.authorization.clone());
            }
            if let Some(reason) = &reason {
                builder = builder.header("x-audit-log-reason", reason);
            }
            let request = prepare(builder)?.build().map_err(Error::http)?;
            let permit = acquire(&self.limits, &route, paced).await;
            if let Some(key) = rejection_key {
                self.rejections.lock().await.admit(key, authenticated)?;
            }
            let response = self.http.execute(request).await;
            let backoff = Duration::from_millis(500 << attempt);
            let remaining = attempt + 1 < self.options.max_attempts;
            let response = match response {
                Ok(response) => response,
                Err(error) if !repeatable || !remaining => return Err(Error::http(error)),
                Err(_) => {
                    drop(permit);
                    sleep(backoff).await;
                    continue;
                }
            };
            let status = response.status();
            let headers = response.headers();
            let retry_header = header(headers, "retry-after").and_then(retry_after);
            let global_header = header(headers, "x-ratelimit-global") == Some("true");
            let request_id = header(headers, "x-request-id").map(str::to_owned);
            let rate_limited = status == StatusCode::TOO_MANY_REQUESTS;
            {
                let mut limits = self.limits.lock().await;
                limits.learn(&route, &major, headers);
                if rate_limited {
                    limits.block(
                        &route,
                        retry_header.unwrap_or(UNKNOWN_RETRY_DELAY),
                        global_header,
                    );
                }
            }
            if status.is_success()
                && let Some(key) = rejection_key
            {
                self.rejections.lock().await.success(key, authenticated);
            }
            let held_permit = (rate_limited || rejection_key.is_some() && guarded_status(status))
                .then_some(permit);
            if status.is_success() {
                let bytes = read_body(response, 2 << 20).await?;
                return Ok(serde_json::from_slice(if bytes.is_empty() {
                    b"null"
                } else {
                    &bytes
                })?);
            }
            let body: Value = read_body(response, 64 << 10)
                .await
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default();
            let retry_after = body["retry_after"]
                .as_f64()
                .and_then(duration)
                .or_else(|| body["retry_after"].as_str().and_then(retry_after))
                .or(retry_header);
            let code = body["code"].as_str();
            let error = ApiError {
                status,
                code: code.map(str::to_owned),
                message: body["message"].as_str().map(str::to_owned),
                errors: body["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|field| {
                        Some(crate::FieldError {
                            path: field["path"].as_str()?.to_owned(),
                            code: field["code"].as_str()?.to_owned(),
                            message: field["message"].as_str()?.to_owned(),
                        })
                    })
                    .collect(),
                retry_after,
                request_id,
                global: global_header || body["global"].as_bool() == Some(true),
            };
            if guarded_status(status)
                && let Some(key) = rejection_key
            {
                self.rejections
                    .lock()
                    .await
                    .record(key, authenticated, rejection_limit, &error);
            }
            let delay = if rate_limited {
                let delay = retry_after.unwrap_or(backoff);
                self.limits.lock().await.block(
                    &route,
                    delay,
                    global_header || body["global"].as_bool() == Some(true),
                );
                Some(delay)
            } else if status == StatusCode::LOCKED {
                Some(retry_after.unwrap_or_default().max(Duration::from_secs(1)))
            } else if status.is_server_error() && repeatable {
                Some(retry_after.unwrap_or(backoff).max(backoff))
            } else {
                None
            };
            drop(held_permit);
            if status == StatusCode::FORBIDDEN
                && authenticated
                && let (Some(logger), Some(key), Some(reason)) =
                    (&self.logger, request_key, permission_denial(code))
            {
                let should_report = self
                    .rejections
                    .lock()
                    .await
                    .should_report_permission_denial(key);
                if should_report {
                    let guild_id = match path {
                        ["guilds", guild, ..] if is_id(guild) => Some((*guild).into()),
                        _ => None,
                    };
                    logger.emit(ClientLog::PermissionDenied {
                        method: method.clone(),
                        guild_id,
                        reason,
                    });
                }
            }
            if let Some(delay) = delay.filter(|delay| remaining && *delay <= MAX_RETRY_DELAY)
                && code != Some("SPAM_BLOCKED")
            {
                sleep(delay).await;
                continue;
            }
            return Err(Box::new(error).into());
        }
        unreachable!("the final attempt always returns")
    }
}

fn permission_denial(code: Option<&str>) -> Option<PermissionDenial> {
    match code {
        Some("MISSING_PERMISSIONS") => Some(PermissionDenial::MissingPermissions),
        Some("MISSING_ACCESS") => Some(PermissionDenial::MissingAccess),
        _ => None,
    }
}

fn audit_reason(reason: &str) -> Result<String> {
    let trimmed = reason.trim();
    if trimmed.is_empty() || reason.encode_utf16().count() > 512 || reason.contains(['\r', '\n']) {
        return Err(Error::Configuration("invalid Micup audit log reason"));
    }
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut encoded = String::new();
    for byte in trimmed.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(char::from(HEX[usize::from(byte >> 4)]));
            encoded.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    Ok(encoded)
}
