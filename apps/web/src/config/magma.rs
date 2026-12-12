//! The MAGMA poller (`gfc_magma::MagmaHub`) as a container service, started when
//! the application boots. It polls the MAGMA API only with `GFC_MAGMA_LIVE=true`;
//! otherwise it is an empty SIMULASI hub that never sends a request (tests,
//! local work without the team credentials).

use gfc_magma::{FixtureSource, HubConfig, MagmaClient, MagmaConfig, MagmaError, MagmaHub};
use laravel::config::Section;

#[derive(Clone, Section)]
pub struct Magma {
    /// Poll the real MAGMA API (LIVE). Off unless set, so nothing calls MAGMA by accident.
    #[env("GFC_MAGMA_LIVE", default = false)]
    pub live: bool,

    #[env("MAGMA_BASE_URL")]
    pub base_url: Option<String>,

    #[env("MAGMA_APP_ID")]
    pub app_id: Option<String>,

    #[env("MAGMA_SECRET_KEY")]
    pub secret_key: Option<String>,

    #[env("MAGMA_TOKEN_STATE_PATH")]
    pub token_state_path: Option<String>,

    #[env("MAGMA_CACHE_TTL_SECS")]
    pub cache_ttl_secs: Option<String>,

    #[env("MAGMA_STALE_AFTER_SECS")]
    pub stale_after_secs: Option<String>,

    #[env("MAGMA_CACHE_DIR")]
    pub cache_dir: Option<String>,

    /// Expands a leading `~/` in the paths above.
    #[env("HOME")]
    pub home: Option<String>,
}

impl Magma {
    fn get(&self, key: &str) -> Option<String> {
        let value = match key {
            "MAGMA_BASE_URL" => &self.base_url,
            "MAGMA_APP_ID" => &self.app_id,
            "MAGMA_SECRET_KEY" => &self.secret_key,
            "MAGMA_TOKEN_STATE_PATH" => &self.token_state_path,
            "MAGMA_CACHE_TTL_SECS" => &self.cache_ttl_secs,
            "MAGMA_STALE_AFTER_SECS" => &self.stale_after_secs,
            "MAGMA_CACHE_DIR" => &self.cache_dir,
            "HOME" => &self.home,
            _ => return None,
        };
        value.clone()
    }
}

#[laravel::container::singleton]
async fn magma_hub(config: Section<Magma>) -> laravel::Result<MagmaHub> {
    let lookup = |key: &str| config.get(key);
    let started = if config.live {
        let hub = HubConfig::from_lookup(lookup).map_err(magma_error)?;
        let client = MagmaConfig::from_lookup(lookup)
            .and_then(MagmaClient::new)
            .map_err(magma_error)?;
        MagmaHub::start(client, hub)
    } else {
        let hub = HubConfig {
            schedule: Vec::new(),
            ..HubConfig::default()
        };
        MagmaHub::start(FixtureSource::new(), hub)
    };
    started.map_err(magma_error)
}

fn magma_error(error: MagmaError) -> laravel::Error {
    laravel::Error::msg(format!("MAGMA: {error}"))
}
