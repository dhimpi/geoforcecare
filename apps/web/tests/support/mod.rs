//! Shared test helpers.
//!
//! [`live_hub`] is a MAGMA poller that reports `LIVE` but reads a local fixture, so
//! LIVE code paths can be tested without any request to MAGMA. The fixture data is
//! made up for tests (same shape as MAGMA's answers); it is not real MAGMA data.

#![allow(dead_code)]

use std::time::Duration;

use gfc_magma::{DataMode, Fetched, FixtureSource, HubConfig, LoginPolicy, MagmaError, MagmaHub, MagmaSource};

/// Level text the LIVE fixture publishes for both fixture volcanoes.
pub const LIVE_LEVEL_TEXT: &str = "Level II (Waspada)";
/// Recommendation the LIVE fixture publishes for [`LIVE_CODE`], with a newline and
/// quotes so byte-for-byte handling is visible.
pub const LIVE_RECOMMENDATION: &str = "Masyarakat tidak memasuki radius 3 km dari kawah \"Uji\".\nTetap tenang.";
/// Code of the fixture volcano whose summit is far from the SIMULASI demo crater.
pub const LIVE_CODE: &str = "AAA";
/// Summit of [`LIVE_CODE`].
pub const LIVE_SUMMIT: (f64, f64) = (-7.5, 110.4);
/// Recommendation the LIVE fixture publishes for `MAR`.
pub const MAR_RECOMMENDATION: &str = "Masyarakat tidak memasuki wilayah radius 3 km dari pusat aktivitas.";

const STATUS_DATE: &str = r#"{"url":"https://contoh.invalid","latest":[
    {"level":2,"status":"Level II (Waspada)","jumlah":2,
     "daftar_gunungapi":[{"name":"Gunung Uji A","date":"2026-12-09"},
                         {"name":"Gunung Uji Marapi","date":"2026-12-08"}]}]}"#;

const VOLCANO_LIST: &str = r#"[
    {"ga_code":"AAA","ga_nama_gapi":"Gunung Uji A","ga_status":2,"ga_lat_gapi":-7.5,"ga_lon_gapi":110.4},
    {"ga_code":"MAR","ga_nama_gapi":"Gunung Uji Marapi","ga_status":2,"ga_lat_gapi":-0.3808,"ga_lon_gapi":100.4736}]"#;

const VAR: &str = r#"[{"gunung_api":{"code":"AAA","nama":"Gunung Uji A","status":2},
    "laporan_terakhir":{"noticenumber":"202612090600","tanggal":"2026-12-09",
    "rekomendasi":"Masyarakat tidak memasuki radius 3 km dari kawah \"Uji\".\nTetap tenang."}},
    {"gunung_api":{"code":"MAR","nama":"Gunung Uji Marapi","status":2},
    "laporan_terakhir":{"noticenumber":"202612080600","tanggal":"2026-12-08",
    "rekomendasi":"Masyarakat tidak memasuki wilayah radius 3 km dari pusat aktivitas."}}]"#;

/// A fixture that the hub treats as LIVE.
struct LiveFixture(FixtureSource);

impl MagmaSource for LiveFixture {
    fn mode(&self) -> DataMode {
        DataMode::Live
    }

    async fn prepare_token(&mut self, policy: LoginPolicy) -> Result<(), MagmaError> {
        self.0.prepare_token(policy).await
    }

    async fn fetch(&mut self, path_and_query: &str) -> Result<Fetched, MagmaError> {
        self.0.fetch(path_and_query).await
    }
}

/// A LIVE-mode hub that has finished its first poll of the fixture.
pub async fn live_hub() -> MagmaHub {
    let source = FixtureSource::new();
    source.set_body("/api/v2/volcano/list/status-date", "application/json", STATUS_DATE);
    source.set_body("/api/v2/volcano/list", "application/json", VOLCANO_LIST);
    source.set_body("/api/v2/volcano/var", "application/json", VAR);
    let hub = MagmaHub::start(LiveFixture(source), HubConfig::default()).expect("start hub");
    for _ in 0..300 {
        if hub.status_date().is_some() && hub.volcano_list().is_some() && hub.var().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(hub.mode(), DataMode::Live);
    hub
}
