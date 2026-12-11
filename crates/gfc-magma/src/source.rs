//! Sources the hub polls: the MAGMA client (LIVE) and canned fixtures (SIMULASI).

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::MagmaError;
use crate::attributed::DataMode;
use crate::client::{Fetched, MagmaClient, now_unix};
use crate::endpoints::{self, Auth};

/// Whether the hub may send a login request when no usable token is stored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LoginPolicy {
    /// Reuse the stored token only; never log in. The default, because one person
    /// per team holds the login (SECURITY.md §5.1).
    #[default]
    ReuseTokenOnly,
    /// Log in when no usable token is stored and the hourly guard allows it.
    AllowLogin,
}

/// Something the hub can poll.
pub trait MagmaSource: Send + 'static {
    /// LIVE or SIMULASI, fixed for the lifetime of the source.
    fn mode(&self) -> DataMode;

    /// Makes a usable token available for bearer endpoints under `policy`.
    fn prepare_token(
        &mut self,
        policy: LoginPolicy,
    ) -> impl Future<Output = Result<(), MagmaError>> + Send;

    /// GETs one documented endpoint (path plus optional query).
    fn fetch(
        &mut self,
        path_and_query: &str,
    ) -> impl Future<Output = Result<Fetched, MagmaError>> + Send;
}

impl MagmaSource for MagmaClient {
    fn mode(&self) -> DataMode {
        DataMode::Live
    }

    async fn prepare_token(&mut self, policy: LoginPolicy) -> Result<(), MagmaError> {
        match policy {
            LoginPolicy::AllowLogin => self.ensure_token().await.map(|_| ()),
            LoginPolicy::ReuseTokenOnly if self.has_usable_token() => Ok(()),
            LoginPolicy::ReuseTokenOnly => Err(MagmaError::NoToken),
        }
    }

    async fn fetch(&mut self, path_and_query: &str) -> Result<Fetched, MagmaError> {
        self.get(path_and_query).await
    }
}

/// Canned responses for SIMULASI mode and tests. Clones share their state, so a
/// test can change responses while the hub owns a clone. Like the real client,
/// it serves documented endpoints only.
#[derive(Debug, Clone, Default)]
pub struct FixtureSource {
    inner: Arc<Mutex<FixtureState>>,
}

#[derive(Debug, Default)]
struct FixtureState {
    replies: HashMap<String, Reply>,
    calls: HashMap<String, u32>,
    no_token: bool,
    fetched_at_unix: Option<u64>,
}

#[derive(Debug, Clone)]
enum Reply {
    Body {
        content_type: String,
        body: Vec<u8>,
    },
    Status {
        status: u16,
        retry_after_secs: Option<u64>,
    },
    Transport,
}

impl FixtureSource {
    /// Empty source: every documented path answers 404 until it is set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers `path_and_query` with 200 and `body`.
    pub fn set_body(&self, path_and_query: &str, content_type: &str, body: impl Into<Vec<u8>>) {
        let reply = Reply::Body {
            content_type: content_type.to_owned(),
            body: body.into(),
        };
        self.set(path_and_query, reply);
    }

    /// Answers `path_and_query` with an HTTP error status.
    pub fn set_status(&self, path_and_query: &str, status: u16, retry_after_secs: Option<u64>) {
        let reply = Reply::Status {
            status,
            retry_after_secs,
        };
        self.set(path_and_query, reply);
    }

    /// Makes `path_and_query` fail as if the network were down.
    pub fn set_transport_error(&self, path_and_query: &str) {
        self.set(path_and_query, Reply::Transport);
    }

    /// `false` simulates a missing token: bearer endpoints fail with
    /// [`MagmaError::NoToken`] and nothing is "sent".
    pub fn set_token_available(&self, available: bool) {
        self.lock().no_token = !available;
    }

    /// Pins the reported fetch time (default: the current time).
    pub fn set_fetched_at(&self, fetched_at_unix: Option<u64>) {
        self.lock().fetched_at_unix = fetched_at_unix;
    }

    /// Requests for `path_and_query` that reached the "network".
    pub fn calls(&self, path_and_query: &str) -> u32 {
        self.lock().calls.get(path_and_query).copied().unwrap_or(0)
    }

    /// All requests that reached the "network".
    pub fn total_calls(&self) -> u32 {
        self.lock().calls.values().sum()
    }

    fn set(&self, path_and_query: &str, reply: Reply) {
        self.lock().replies.insert(path_and_query.to_owned(), reply);
    }

    fn lock(&self) -> MutexGuard<'_, FixtureState> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl MagmaSource for FixtureSource {
    fn mode(&self) -> DataMode {
        DataMode::Simulasi
    }

    async fn prepare_token(&mut self, _policy: LoginPolicy) -> Result<(), MagmaError> {
        if self.lock().no_token {
            Err(MagmaError::NoToken)
        } else {
            Ok(())
        }
    }

    async fn fetch(&mut self, path_and_query: &str) -> Result<Fetched, MagmaError> {
        let path = path_and_query
            .split_once('?')
            .map_or(path_and_query, |(p, _)| p);
        let endpoint = endpoints::match_documented(path)
            .ok_or_else(|| MagmaError::UndocumentedEndpoint(path.to_owned()))?;
        let mut state = self.lock();
        if endpoint.auth == Auth::Bearer && state.no_token {
            return Err(MagmaError::NoToken);
        }
        *state.calls.entry(path_and_query.to_owned()).or_default() += 1;
        match state.replies.get(path_and_query).cloned() {
            Some(Reply::Body { content_type, body }) => Ok(Fetched {
                path_and_query: path_and_query.to_owned(),
                endpoint,
                status: 200,
                content_type: Some(content_type),
                body,
                fetched_at_unix: state.fetched_at_unix.unwrap_or_else(now_unix),
            }),
            Some(Reply::Status {
                status,
                retry_after_secs,
            }) => Err(MagmaError::Http {
                status,
                retry_after_secs,
                message: "fixture".into(),
            }),
            Some(Reply::Transport) => Err(MagmaError::Transport("fixture: koneksi gagal".into())),
            None => Err(MagmaError::Http {
                status: 404,
                retry_after_secs: None,
                message: "fixture: tidak ada data".into(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::MagmaConfig;

    const FEED: &str = "/api/public/cap/feed";
    const STATUS: &str = "/api/v2/volcano/list/status-date";

    #[tokio::test]
    async fn fixture_is_simulation_and_serves_bodies() {
        let mut f = FixtureSource::new();
        f.set_body(FEED, "application/atom+xml", "<feed/>");
        assert_eq!(f.mode(), DataMode::Simulasi);
        let got = f.fetch(FEED).await.unwrap();
        assert_eq!(got.body, b"<feed/>");
        assert_eq!(got.endpoint.template, FEED);
        assert_eq!(got.content_type.as_deref(), Some("application/atom+xml"));
        assert_eq!(f.calls(FEED), 1);
        assert_eq!(f.total_calls(), 1);
    }

    #[tokio::test]
    async fn fixture_refuses_undocumented_paths_before_counting() {
        let mut f = FixtureSource::new();
        let err = f.fetch("/api/v2/admin/users").await.unwrap_err();
        assert!(matches!(err, MagmaError::UndocumentedEndpoint(_)), "{err}");
        assert_eq!(f.total_calls(), 0);
    }

    #[tokio::test]
    async fn fixture_reports_http_errors_and_transport_failures() {
        let mut f = FixtureSource::new();
        f.set_status(STATUS, 429, Some(120));
        f.set_transport_error(FEED);
        assert!(matches!(
            f.fetch(STATUS).await,
            Err(MagmaError::Http {
                status: 429,
                retry_after_secs: Some(120),
                ..
            })
        ));
        assert!(matches!(f.fetch(FEED).await, Err(MagmaError::Transport(_))));
        assert!(matches!(
            f.fetch("/api/v2/volcano/var").await,
            Err(MagmaError::Http { status: 404, .. })
        ));
        assert_eq!(f.total_calls(), 3);
    }

    #[tokio::test]
    async fn fixture_without_token_refuses_bearer_endpoints_only() {
        let mut f = FixtureSource::new();
        f.set_token_available(false);
        f.set_body(FEED, "application/atom+xml", "<feed/>");
        f.set_body(STATUS, "application/json", "{}");
        assert!(matches!(
            f.prepare_token(LoginPolicy::AllowLogin).await,
            Err(MagmaError::NoToken)
        ));
        assert!(matches!(f.fetch(STATUS).await, Err(MagmaError::NoToken)));
        assert!(f.fetch(FEED).await.is_ok());
        assert_eq!(f.calls(STATUS), 0);
    }

    #[tokio::test]
    async fn fixture_fetch_time_can_be_pinned() {
        let mut f = FixtureSource::new();
        f.set_body(FEED, "application/atom+xml", "<feed/>");
        f.set_fetched_at(Some(42));
        assert_eq!(f.fetch(FEED).await.unwrap().fetched_at_unix, 42);
    }

    #[tokio::test]
    async fn client_is_live_and_reuse_only_policy_never_logs_in() {
        let dir = std::env::temp_dir().join(format!("gfc-magma-source-{}", std::process::id()));
        let state = dir.join("magma_token.json");
        let state = state.to_str().unwrap().to_owned();
        let vars = [
            // Port 9 on loopback: nothing listens, so a login attempt fails locally.
            ("MAGMA_BASE_URL", "https://127.0.0.1:9"),
            ("MAGMA_APP_ID", "0f8fad5b-d9cb-469f-a165-70867728950e"),
            ("MAGMA_SECRET_KEY", "uji-rahasia"),
            ("MAGMA_TOKEN_STATE_PATH", state.as_str()),
            ("MAGMA_CACHE_TTL_SECS", "60"),
        ];
        let cfg = MagmaConfig::from_lookup(|k| {
            vars.iter()
                .find(|(key, _)| *key == k)
                .map(|(_, v)| (*v).to_owned())
        })
        .unwrap();
        let mut client = MagmaClient::new(cfg).unwrap();
        assert_eq!(MagmaSource::mode(&client), DataMode::Live);
        // No stored token. A login attempt would end in a transport error instead.
        let err = client
            .prepare_token(LoginPolicy::ReuseTokenOnly)
            .await
            .unwrap_err();
        assert!(matches!(err, MagmaError::NoToken), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
