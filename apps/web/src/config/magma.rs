//! The MAGMA poller (`gfc_magma::MagmaHub`) as a container service, started when
//! the application boots. It polls the MAGMA API only with `GFC_MAGMA_LIVE=true`;
//! otherwise it is an empty SIMULASI hub that never sends a request (tests,
//! local work without the team credentials).
//!
//! `GFC_MAGMA_FIXTURES=true` fills that SIMULASI hub with three synthetic
//! volcanoes so the map and cards can be exercised without touching the real
//! API. The hub mode stays SIMULASI, so every screen keeps its watermark and no
//! row is presented as an official MAGMA status.

use gfc_magma::{FixtureSource, HubConfig, MagmaClient, MagmaConfig, MagmaError, MagmaHub};
use laravel::config::Section;
use serde_json::json;

#[derive(Clone, Section)]
pub struct Magma {
    /// Poll the real MAGMA API (LIVE). Off unless set, so nothing calls MAGMA by accident.
    #[env("GFC_MAGMA_LIVE", default = false)]
    pub live: bool,

    /// Seed the SIMULASI hub with synthetic demo rows (no network).
    #[env("GFC_MAGMA_FIXTURES", default = false)]
    pub fixtures: bool,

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
    } else if config.fixtures {
        let source = FixtureSource::new();
        seed_demo(&source);
        MagmaHub::start(source, HubConfig::default())
    } else {
        let hub = HubConfig {
            schedule: Vec::new(),
            ..HubConfig::default()
        };
        MagmaHub::start(FixtureSource::new(), hub)
    };
    started.map_err(magma_error)
}

/// Synthetic rows for the SIMULASI hub. Coordinates are the real summits so the
/// map geometry is sensible, but every text is explicitly a demonstration value.
fn seed_demo(source: &FixtureSource) {
    source.set_body(
        "/api/v2/volcano/list/status-date",
        "application/json",
        status_date_json().to_string(),
    );
    source.set_body(
        "/api/v2/volcano/list",
        "application/json",
        volcano_list_json().to_string(),
    );
    source.set_body(
        "/api/v2/volcano/var",
        "application/json",
        var_json().to_string(),
    );
}

fn status_date_json() -> serde_json::Value {
    // The level's "tanggal berlaku" is deliberately different from the VAR date:
    // ADR-0004 §3.1–3.2 keeps the two facts apart.
    let rows = [
        ("Marapi", 2_i64, "2025-11-04"),
        ("Ibu", 2, "2026-12-12"),
        ("Semeru", 3, "2026-12-10"),
    ];
    let latest: Vec<serde_json::Value> = (1..=4)
        .map(|level| {
            let daftar: Vec<serde_json::Value> = rows
                .iter()
                .filter(|row| row.1 == level)
                .map(|(name, _, date)| json!({ "name": name, "date": date }))
                .collect();
            json!({
                "level": level,
                "status": match level {
                    1 => "Level I (Normal)",
                    2 => "Level II (Waspada)",
                    3 => "Level III (Siaga)",
                    _ => "Level IV (Awas)",
                },
                "jumlah": daftar.len(),
                "daftar_gunungapi": daftar,
            })
        })
        .collect();
    json!({ "url": "https://contoh.invalid/status", "latest": latest })
}

fn volcano_list_json() -> serde_json::Value {
    let rows = [
        ("MAR", "Marapi", 2, -0.381, 100.473, 2891.0),
        ("IBU", "Ibu", 2, 1.488, 127.630, 1325.0),
        ("SEM", "Semeru", 3, -8.108, 112.922, 3676.0),
    ];
    let list: Vec<serde_json::Value> = rows
        .iter()
        .map(|(code, name, level, lat, lon, elevation)| {
            json!({
                "ga_code": code,
                "ga_nama_gapi": name,
                "ga_kab_gapi": "Contoh",
                "ga_prov_gapi": "Contoh",
                "ga_koter_gapi": "Contoh",
                "ga_elev_gapi": elevation,
                "ga_lat_gapi": lat,
                "ga_lon_gapi": lon,
                "ga_status": level,
                "has_vona": false,
                "url": "https://contoh.invalid/list",
                "since": { "date": "2026-12-12 00:00:00.000000", "timezone_type": 3, "timezone": "Asia/Jakarta" }
            })
        })
        .collect();
    serde_json::Value::Array(list)
}

fn var_json() -> serde_json::Value {
    let rows = [
        (
            "MAR",
            "Marapi",
            2,
            -0.381,
            100.473,
            "Contoh SIMULASI: masyarakat dan pendaki agar tidak beraktivitas di dalam radius 3 km dari kawah Verbeek.",
        ),
        (
            "IBU",
            "Ibu",
            2,
            1.488,
            127.630,
            "Contoh SIMULASI: tidak beraktivitas di dalam radius 2 km dan perluasan sektoral 3.5 km ke arah utara kawah.",
        ),
        (
            "SEM",
            "Semeru",
            3,
            -8.108,
            112.922,
            "Contoh SIMULASI: tidak beraktivitas di dalam radius 5 km dari kawah Jonggring Saloko dan sektor tenggara 13 km.",
        ),
    ];
    let list: Vec<serde_json::Value> = rows
        .iter()
        .map(|(code, name, level, lat, lon, recommendation)| {
            json!({
                "gunung_api": {
                    "code": code,
                    "nama": name,
                    "deskripsi": "Data SIMULASI untuk demonstrasi",
                    "status": level,
                    "koordinat": { "latitude": lat, "longitude": lon },
                    "elevation": 2891.0
                },
                "laporan_terakhir": {
                    "noticenumber": "202612120600",
                    "tanggal": "2026-12-12",
                    "dibuat_oleh": "Data SIMULASI",
                    "visual": { "deskripsi": "contoh", "lainnya": "contoh", "foto": "contoh" },
                    "klimatologi": { "deskripsi": "contoh" },
                    "gempa": { "deskripsi": ["contoh"], "grafik": "contoh" },
                    "rekomendasi": recommendation
                },
                "url": "https://contoh.invalid/var",
                "share": { "url": "u", "description": "d", "photo": "p" }
            })
        })
        .collect();
    serde_json::Value::Array(list)
}

fn magma_error(error: MagmaError) -> laravel::Error {
    laravel::Error::msg(format!("MAGMA: {error}"))
}
