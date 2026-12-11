//! HTTP client — the only path from GFC to the MAGMA API (CLAUDE.md §2.1, §18).
//!
//! - Logs in at most once per hour (guard in [`TokenState`]) and reuses the stored token.
//! - Spaces requests by the configured minimum interval (≥ 1 s, i.e. ≤ 60/min).
//! - Refuses paths outside [`endpoints::DOCUMENTED`] before sending anything.
//! - Never retries on its own; a 429 surfaces with its `Retry-After`.
//! - Never puts a URL into an error, and redacts credentials from server messages.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::{StatusCode, Url, header};
use serde::Deserialize;
use zeroize::Zeroizing;

use crate::MagmaError;
use crate::config::MagmaConfig;
use crate::endpoints::{self, Auth, Endpoint, LOGIN_PATH};
use crate::token::{self, TokenState};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MESSAGE_MAX_CHARS: usize = 300;
const REDACTED: &str = "<disensor>";

/// One successful GET.
#[derive(Debug)]
pub struct Fetched {
    /// Path and query as requested (never contains credentials).
    pub path_and_query: String,
    /// The documented endpoint it matched.
    pub endpoint: &'static Endpoint,
    /// HTTP status (2xx).
    pub status: u16,
    /// `Content-Type` header, if any.
    pub content_type: Option<String>,
    /// Raw response body.
    pub body: Vec<u8>,
    /// When GFC received the response (Unix seconds): the "waktu diambil" shown with the data.
    pub fetched_at_unix: u64,
}

/// Non-secret facts about the stored token.
#[derive(Debug, Clone)]
pub struct TokenInfo {
    /// `type` from the login response.
    pub token_type: Option<String>,
    /// `expired_at` from the login response.
    pub expired_at: Option<String>,
    /// `days_remaining` from the login response.
    pub days_remaining: Option<i64>,
    /// Unix time of the last successful login.
    pub last_login_ok_at: Option<u64>,
    /// End of validity derived from `expired_at` (Unix seconds).
    pub expires_at_unix: Option<u64>,
}

/// Where the token used for the next requests came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSource {
    /// Stored token reused; no login request was sent.
    Reused,
    /// One login request was sent and succeeded.
    LoggedIn,
}

/// MAGMA API client. Holds the token state and paces every request.
#[derive(Debug)]
pub struct MagmaClient {
    cfg: MagmaConfig,
    http: reqwest::Client,
    state: TokenState,
    last_request: Option<Instant>,
}

impl MagmaClient {
    /// Builds the HTTPS-only client and loads the stored token state.
    pub fn new(cfg: MagmaConfig) -> Result<Self, MagmaError> {
        let http = reqwest::Client::builder()
            .https_only(true)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(concat!("gfc-magma/", env!("CARGO_PKG_VERSION")))
            .build()?;
        let state = token::load(&cfg.token_state_path)?;
        Ok(Self {
            cfg,
            http,
            state,
            last_request: None,
        })
    }

    /// Non-secret token facts, for logs and the UI.
    pub fn token_info(&self) -> TokenInfo {
        TokenInfo {
            token_type: self.state.token_type.clone(),
            expired_at: self.state.expired_at.clone(),
            days_remaining: self.state.days_remaining,
            last_login_ok_at: self.state.last_login_ok_at,
            expires_at_unix: self.state.token_expires_at_unix(),
        }
    }

    /// `true` if the stored token can be used now, without logging in.
    pub fn has_usable_token(&self) -> bool {
        self.state.token_usable(now_unix())
    }

    /// Makes sure a usable token exists: reuses the stored one, or logs in once
    /// if the guard allows it.
    pub async fn ensure_token(&mut self) -> Result<TokenSource, MagmaError> {
        let now = now_unix();
        if self.state.token_usable(now) {
            return Ok(TokenSource::Reused);
        }
        self.state.check_login_allowed(now)?;
        self.login(now).await?;
        Ok(TokenSource::LoggedIn)
    }

    async fn login(&mut self, now: u64) -> Result<(), MagmaError> {
        let mut url = self.url(LOGIN_PATH)?;
        url.query_pairs_mut()
            .append_pair("app_id", &self.cfg.app_id)
            .append_pair("secret_key", &self.cfg.secret_key);

        self.pace().await;
        let response = self
            .http
            .post(url)
            .header(header::ACCEPT, "application/json")
            .send()
            .await?;
        let status = response.status();
        let retry_after = retry_after_secs(response.headers());
        let body = Zeroizing::new(response.bytes().await?.to_vec());

        if status.is_success() {
            #[derive(Deserialize)]
            struct LoginResponse {
                token: String,
                #[serde(rename = "type")]
                token_type: Option<String>,
                days_remaining: Option<i64>,
                expired_at: Option<String>,
            }
            return match serde_json::from_slice::<LoginResponse>(&body) {
                Ok(r) if !r.token.is_empty() => {
                    self.state.record_login(
                        now,
                        r.token,
                        r.token_type,
                        r.expired_at,
                        r.days_remaining,
                    );
                    token::save(&self.cfg.token_state_path, &self.state)
                }
                _ => {
                    // Keep the raw 200 response (0600) so a valid token is never lost;
                    // the login still counts against the hourly limit.
                    let raw = raw_path(&self.cfg.token_state_path);
                    token::save_raw(&raw, &body)?;
                    self.state.last_login_ok_at = Some(now);
                    token::save(&self.cfg.token_state_path, &self.state)?;
                    Err(MagmaError::Parse(format!(
                        "respons login 200 tidak sesuai dokumentasi; respons mentah disimpan (0600) di {}",
                        raw.display()
                    )))
                }
            };
        }

        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            self.state.record_failed_login(now);
            token::save(&self.cfg.token_state_path, &self.state)?;
        }
        Err(MagmaError::Http {
            status: status.as_u16(),
            retry_after_secs: retry_after,
            message: self.redact(&server_message(&body)),
        })
    }

    /// GET a documented endpoint. `path_and_query` starts with `/api/…` and may
    /// carry documented query parameters.
    pub async fn get(&mut self, path_and_query: &str) -> Result<Fetched, MagmaError> {
        let path = path_and_query
            .split_once('?')
            .map_or(path_and_query, |(p, _)| p);
        let endpoint = endpoints::match_documented(path)
            .ok_or_else(|| MagmaError::UndocumentedEndpoint(path.to_owned()))?;
        let url = self.url(path_and_query)?;

        let mut request = self.http.get(url).header(
            header::ACCEPT,
            "application/json, application/xml;q=0.9, */*;q=0.5",
        );
        if endpoint.auth == Auth::Bearer {
            let token = self.state.token().ok_or(MagmaError::NoToken)?;
            request = request.bearer_auth(token);
        }

        self.pace().await;
        let response = request.send().await?;
        let status = response.status().as_u16();
        let retry_after = retry_after_secs(response.headers());
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await?.to_vec();

        if (200..300).contains(&status) {
            Ok(Fetched {
                path_and_query: path_and_query.to_owned(),
                endpoint,
                status,
                content_type,
                body,
                fetched_at_unix: now_unix(),
            })
        } else {
            Err(MagmaError::Http {
                status,
                retry_after_secs: retry_after,
                message: self.redact(&server_message(&body)),
            })
        }
    }

    fn url(&self, path_and_query: &str) -> Result<Url, MagmaError> {
        // `Url::join` would drop the `/data` prefix of the base URL, so concatenate.
        let base = self.cfg.base_url.as_str().trim_end_matches('/');
        Url::parse(&format!("{base}{path_and_query}"))
            .map_err(|_| MagmaError::Config("gagal menyusun URL dari MAGMA_BASE_URL".into()))
    }

    fn redact(&self, message: &str) -> String {
        let mut out = message.to_owned();
        let secrets = [
            Some(self.cfg.secret_key.as_str()),
            Some(self.cfg.app_id.as_str()),
            self.state.token(),
        ];
        for secret in secrets.into_iter().flatten().filter(|s| !s.is_empty()) {
            out = out.replace(secret, REDACTED);
        }
        out
    }

    async fn pace(&mut self) {
        if let Some(last) = self.last_request {
            let next = last + self.cfg.min_request_interval;
            let now = Instant::now();
            if next > now {
                tokio::time::sleep(next - now).await;
            }
        }
        self.last_request = Some(Instant::now());
    }
}

pub(crate) fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn retry_after_secs(headers: &header::HeaderMap) -> Option<u64> {
    headers
        .get(header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The server's `message` field (plus Laravel-style `errors` details, e.g. which
/// parameter failed validation) if the body is JSON, else the body text; truncated.
fn server_message(body: &[u8]) -> String {
    let text = match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(v) => {
            let mut text = v
                .get("message")
                .and_then(|m| m.as_str())
                .map_or_else(|| v.to_string(), str::to_owned);
            if let Some(errors) = v.get("errors").filter(|e| !e.is_null()) {
                text.push_str(" — ");
                text.push_str(&errors.to_string());
            }
            text
        }
        Err(_) => String::from_utf8_lossy(body).into_owned(),
    };
    text.chars().take(MESSAGE_MAX_CHARS).collect()
}

fn raw_path(state_path: &Path) -> PathBuf {
    let mut name = state_path.as_os_str().to_owned();
    name.push(".raw");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP_ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
    const SECRET: &str = "uji-rahasia-yang-tidak-boleh-bocor";

    fn client(tag: &str) -> (MagmaClient, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("gfc-magma-client-{tag}-{}", std::process::id()));
        let state = dir.join("magma_token.json");
        let state = state.to_str().unwrap().to_owned();
        let vars = [
            // Port 9 on loopback: nothing listens, so the request fails locally.
            ("MAGMA_BASE_URL", "https://127.0.0.1:9"),
            ("MAGMA_APP_ID", APP_ID),
            ("MAGMA_SECRET_KEY", SECRET),
            ("MAGMA_TOKEN_STATE_PATH", state.as_str()),
            ("MAGMA_CACHE_TTL_SECS", "60"),
        ];
        let cfg = MagmaConfig::from_lookup(|k| {
            vars.iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| (*v).to_owned())
        })
        .unwrap();
        (MagmaClient::new(cfg).unwrap(), dir)
    }

    #[tokio::test]
    async fn undocumented_path_is_refused_before_sending() {
        let (mut c, dir) = client("undoc");
        let err = c.get("/api/v2/admin/users").await.unwrap_err();
        assert!(matches!(err, MagmaError::UndocumentedEndpoint(_)));
        assert!(c.last_request.is_none(), "nothing may be sent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn token_endpoint_without_token_is_refused_before_sending() {
        let (mut c, dir) = client("notoken");
        assert!(matches!(
            c.get("/api/v2/volcano/list").await,
            Err(MagmaError::NoToken)
        ));
        assert!(c.last_request.is_none(), "nothing may be sent");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn failed_login_transport_never_leaks_credentials() {
        let (mut c, dir) = client("leak");
        let err = c.ensure_token().await.unwrap_err();
        let msg = err.to_string();
        assert!(matches!(err, MagmaError::Transport(_)), "{msg}");
        assert!(!msg.contains(SECRET), "secret leaked: {msg}");
        assert!(!msg.contains(APP_ID), "app id leaked: {msg}");
        assert!(!msg.contains("secret_key"), "URL leaked: {msg}");
        assert!(
            c.state.failed_login_at.is_empty(),
            "no HTTP answer, so not a failed login"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn base_url_prefix_is_kept() {
        let (c, dir) = client("url");
        let url = c.url("/api/v2/volcano/list?x=1").unwrap();
        assert_eq!(url.as_str(), "https://127.0.0.1:9/api/v2/volcano/list?x=1");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn server_messages_are_short_and_redacted() {
        let (c, dir) = client("msg");
        assert_eq!(
            server_message(br#"{"message":"Invalid app_id or secret_key"}"#),
            "Invalid app_id or secret_key"
        );
        assert_eq!(server_message(&[b'x'; 500]).len(), MESSAGE_MAX_CHARS);
        let invalid = server_message(
            br#"{"message":"The given data was invalid.","errors":{"end_date":["after today"]}}"#,
        );
        assert!(
            invalid.starts_with("The given data was invalid. — "),
            "{invalid}"
        );
        assert!(invalid.contains("end_date"), "{invalid}");
        assert_eq!(
            c.redact(&format!("echo {SECRET} {APP_ID}")),
            format!("echo {REDACTED} {REDACTED}")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn retry_after_header_is_read() {
        let mut h = header::HeaderMap::new();
        h.insert(
            header::RETRY_AFTER,
            header::HeaderValue::from_static("3599"),
        );
        assert_eq!(retry_after_secs(&h), Some(3599));
        assert_eq!(retry_after_secs(&header::HeaderMap::new()), None);
    }
}
