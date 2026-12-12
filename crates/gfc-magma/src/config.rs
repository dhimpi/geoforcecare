//! Adapter configuration from the environment (`.env`, see `.env.example`).
//! Credentials live in [`Zeroizing`] buffers and are redacted from `Debug`.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::Url;
use zeroize::Zeroizing;

use crate::{MIN_CACHE_TTL_SECS, MagmaError};

/// Default minimum gap between two requests: 1 s, i.e. at most 60 requests per
/// minute, the documented per-App-ID limit (ADR-0003).
pub const DEFAULT_MIN_REQUEST_INTERVAL: Duration = Duration::from_secs(1);

/// Validated adapter configuration.
pub struct MagmaConfig {
    pub(crate) base_url: Url,
    pub(crate) app_id: Zeroizing<String>,
    pub(crate) secret_key: Zeroizing<String>,
    pub(crate) token_state_path: PathBuf,
    pub(crate) cache_ttl_secs: u64,
    pub(crate) min_request_interval: Duration,
}

impl fmt::Debug for MagmaConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MagmaConfig")
            .field("base_url", &self.base_url.as_str())
            .field("app_id", &"<disensor>")
            .field("secret_key", &"<disensor>")
            .field("token_state_path", &self.token_state_path)
            .field("cache_ttl_secs", &self.cache_ttl_secs)
            .field("min_request_interval", &self.min_request_interval)
            .finish()
    }
}

impl MagmaConfig {
    /// Reads `MAGMA_*` variables from the process environment.
    pub fn from_env() -> Result<Self, MagmaError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Reads the configuration through `get` (testable without touching the process env).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, MagmaError> {
        let need = |key: &str| {
            get(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .ok_or_else(|| MagmaError::Config(format!("{key} kosong atau tidak di-set")))
        };

        let base_url = parse_base_url(&need("MAGMA_BASE_URL")?)?;

        let app_id = Zeroizing::new(need("MAGMA_APP_ID")?);
        if !is_uuid(&app_id) {
            return Err(MagmaError::Config(
                "MAGMA_APP_ID bukan UUID (dokumentasi: app_id berupa UUID)".into(),
            ));
        }
        let secret_key = Zeroizing::new(need("MAGMA_SECRET_KEY")?);

        let token_state_path = expand_path(&need("MAGMA_TOKEN_STATE_PATH")?, get("HOME"))?;

        let cache_ttl_secs: u64 = need("MAGMA_CACHE_TTL_SECS")?
            .parse()
            .map_err(|_| MagmaError::Config("MAGMA_CACHE_TTL_SECS bukan bilangan bulat".into()))?;
        if cache_ttl_secs < MIN_CACHE_TTL_SECS {
            return Err(MagmaError::Config(format!(
                "MAGMA_CACHE_TTL_SECS minimal {MIN_CACHE_TTL_SECS} s (KTK §3.4)"
            )));
        }

        Ok(Self {
            base_url,
            app_id,
            secret_key,
            token_state_path,
            cache_ttl_secs,
            min_request_interval: DEFAULT_MIN_REQUEST_INTERVAL,
        })
    }

    /// Widens the gap between requests. Values below
    /// [`DEFAULT_MIN_REQUEST_INTERVAL`] are raised to it.
    #[must_use]
    pub fn with_min_request_interval(mut self, interval: Duration) -> Self {
        self.min_request_interval = interval.max(DEFAULT_MIN_REQUEST_INTERVAL);
        self
    }

    /// Base URL, without a trailing slash.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Where the token state is stored (mode 0600).
    pub fn token_state_path(&self) -> &Path {
        &self.token_state_path
    }

    /// Cache TTL in seconds (≥ [`MIN_CACHE_TTL_SECS`]).
    pub fn cache_ttl_secs(&self) -> u64 {
        self.cache_ttl_secs
    }
}

fn parse_base_url(raw: &str) -> Result<Url, MagmaError> {
    let url = Url::parse(raw.trim_end_matches('/'))
        .map_err(|_| MagmaError::Config("MAGMA_BASE_URL bukan URL yang valid".into()))?;
    if url.scheme() != "https" {
        return Err(MagmaError::Config(
            "MAGMA_BASE_URL wajib memakai https".into(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(MagmaError::Config(
            "MAGMA_BASE_URL tidak boleh memuat query atau fragmen".into(),
        ));
    }
    Ok(url)
}

/// `true` for the canonical 8-4-4-4-12 hexadecimal UUID form.
pub(crate) fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Expands a leading `~/` (dotenv loaders do not) and requires an absolute path,
/// so the token file can never land inside the repository by accident.
pub(crate) fn expand_path(raw: &str, home: Option<String>) -> Result<PathBuf, MagmaError> {
    let path = match raw.strip_prefix("~/") {
        Some(rest) => {
            let home = home.filter(|h| !h.is_empty()).ok_or_else(|| {
                MagmaError::Config("HOME tidak di-set, '~' tidak bisa di-expand".into())
            })?;
            PathBuf::from(home).join(rest)
        }
        None => PathBuf::from(raw),
    };
    if !path.is_absolute() && !path.starts_with("/") {
        return Err(MagmaError::Config(
            "MAGMA_TOKEN_STATE_PATH harus path absolut (atau diawali ~/)".into(),
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const APP_ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
    const SECRET: &str = "uji-rahasia-yang-tidak-boleh-bocor";

    fn env(overrides: &[(&str, &str)]) -> HashMap<String, String> {
        let mut m: HashMap<String, String> = [
            ("MAGMA_BASE_URL", "https://vsi.esdm.go.id/data"),
            ("MAGMA_APP_ID", APP_ID),
            ("MAGMA_SECRET_KEY", SECRET),
            ("MAGMA_TOKEN_STATE_PATH", "/var/lib/gfc/magma_token.json"),
            ("MAGMA_CACHE_TTL_SECS", "60"),
            ("HOME", "/home/uji"),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        for (k, v) in overrides {
            m.insert((*k).to_owned(), (*v).to_owned());
        }
        m
    }

    fn load(overrides: &[(&str, &str)]) -> Result<MagmaConfig, MagmaError> {
        let m = env(overrides);
        MagmaConfig::from_lookup(|k| m.get(k).cloned())
    }

    #[test]
    fn valid_config_loads_and_debug_redacts_credentials() {
        let cfg = load(&[]).unwrap();
        assert_eq!(cfg.base_url().as_str(), "https://vsi.esdm.go.id/data");
        assert_eq!(cfg.cache_ttl_secs(), 60);
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains(SECRET), "secret leaked into Debug");
        assert!(!dbg.contains(APP_ID), "app id leaked into Debug");
    }

    #[test]
    fn base_url_must_be_https_without_query() {
        assert!(load(&[("MAGMA_BASE_URL", "http://vsi.esdm.go.id/data")]).is_err());
        assert!(load(&[("MAGMA_BASE_URL", "https://vsi.esdm.go.id/data?x=1")]).is_err());
        let cfg = load(&[("MAGMA_BASE_URL", "https://vsi.esdm.go.id/data/")]).unwrap();
        assert_eq!(cfg.base_url().as_str(), "https://vsi.esdm.go.id/data");
    }

    #[test]
    fn app_id_must_be_uuid_and_secret_present() {
        assert!(load(&[("MAGMA_APP_ID", "bukan-uuid")]).is_err());
        assert!(load(&[("MAGMA_SECRET_KEY", "  ")]).is_err());
        assert!(is_uuid(APP_ID));
        assert!(!is_uuid("0f8fad5b-d9cb-469f-a165-70867728950"));
    }

    #[test]
    fn cache_ttl_respects_competition_minimum() {
        assert!(load(&[("MAGMA_CACHE_TTL_SECS", "2")]).is_err());
        assert!(load(&[("MAGMA_CACHE_TTL_SECS", "abc")]).is_err());
        assert_eq!(
            load(&[("MAGMA_CACHE_TTL_SECS", "3")])
                .unwrap()
                .cache_ttl_secs(),
            3
        );
    }

    #[test]
    fn token_path_expands_tilde_and_rejects_relative() {
        let cfg = load(&[("MAGMA_TOKEN_STATE_PATH", "~/.local/state/gfc/t.json")]).unwrap();
        assert_eq!(
            cfg.token_state_path(),
            PathBuf::from("/home/uji").join(".local/state/gfc/t.json")
        );
        assert!(load(&[("MAGMA_TOKEN_STATE_PATH", "state/t.json")]).is_err());
    }

    #[test]
    fn request_interval_never_goes_below_default() {
        let cfg = load(&[])
            .unwrap()
            .with_min_request_interval(Duration::from_millis(10));
        assert_eq!(cfg.min_request_interval, DEFAULT_MIN_REQUEST_INTERVAL);
        let cfg = load(&[])
            .unwrap()
            .with_min_request_interval(Duration::from_secs(3));
        assert_eq!(cfg.min_request_interval, Duration::from_secs(3));
    }
}
