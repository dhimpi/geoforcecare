//! The Live status endpoint serves MAGMA data as-is, with its attribution, from
//! the poller (`gfc_magma::MagmaHub`). The hub is swapped for a SIMULASI one fed
//! by synthetic data, so no request ever reaches MAGMA.

use std::time::Duration;

use gfc_magma::schedule::{JobKind, PollJob};
use gfc_magma::{FixtureSource, HubConfig, MagmaHub, SIMULATION_SOURCE};
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const STATUS_DATE: &str = r#"{"url":"https://contoh.invalid","latest":[
    {"level":1,"status":"Level I (Normal)","jumlah":1,
     "daftar_gunungapi":[{"name":"Gunung Uji B","date":"2026-01-01"}]},
    {"level":2,"status":"Level II (Waspada)","jumlah":1,
     "daftar_gunungapi":[{"name":"Gunung Uji A","date":"2026-02-01"}]}]}"#;

const VOLCANO_LIST: &str = r#"[
    {"ga_code":"AAA","ga_nama_gapi":"Gunung Uji A","ga_status":2,"ga_lat_gapi":-7.5,"ga_lon_gapi":110.4},
    {"ga_code":"BBB","ga_nama_gapi":"Gunung Uji B","ga_status":2,"ga_lat_gapi":-8.1,"ga_lon_gapi":112.9}]"#;

const VAR: &str = r#"[{"gunung_api":{"code":"AAA","nama":"Gunung Uji A","status":2},
    "laporan_terakhir":{"noticenumber":"202602010600","tanggal":"2026-02-01",
    "rekomendasi":"Radius 2 km —\n \"kawah\" & sekitarnya."}}]"#;

/// A SIMULASI hub that has finished its first poll of the synthetic data.
async fn simulated_hub() -> MagmaHub {
    let source = FixtureSource::new();
    source.set_body("/api/v2/volcano/list/status-date", "application/json", STATUS_DATE);
    source.set_body("/api/v2/volcano/list", "application/json", VOLCANO_LIST);
    source.set_body("/api/v2/volcano/var", "application/json", VAR);
    let hub = MagmaHub::start(source, HubConfig::default()).expect("start hub");
    for _ in 0..300 {
        if hub.status_date().is_some() && hub.volcano_list().is_some() && hub.var().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    hub
}

#[laravel::test]
async fn live_status_serves_magma_data_as_is(app: Application) {
    app.swap(simulated_hub().await);

    let response = app.get("/api/v1/gfc/live/status").await;
    response.assert_status(200);
    let body: Value = response.json();
    assert_eq!(body["ok"], json!(true), "{body}");
    assert_eq!(body["mode"], json!("SIMULASI"), "{body}");
    assert_eq!(body["source"], json!(SIMULATION_SOURCE), "{body}");
    assert_eq!(
        body["disclaimer"],
        json!("Bukan kanal peringatan resmi PVMBG"),
        "{body}"
    );
    assert_eq!(body["stale"], json!(false), "{body}");
    assert!(body["fetched_at"].as_u64().is_some(), "{body}");

    let first = &body["volcanoes"][0];
    assert_eq!(first["name"], json!("Gunung Uji A"), "highest level first: {body}");
    assert_eq!(first["code"], json!("AAA"), "{body}");
    assert_eq!(first["level_text"], json!("Level II (Waspada)"), "{body}");
    assert_eq!(first["level_date"], json!("2026-02-01"), "{body}");
    assert_eq!(body["labels"]["level_date"], json!("Tanggal berlaku"), "{body}");
    assert_eq!(first["recommendation"]["kind"], json!("VAR"), "{body}");
    assert_eq!(
        first["recommendation"]["text"],
        json!("Radius 2 km —\n \"kawah\" & sekitarnya."),
        "{body}"
    );
    assert_eq!(first["needs_verification"], json!(false), "{body}");

    let second = &body["volcanoes"][1];
    assert_eq!(second["name"], json!("Gunung Uji B"), "{body}");
    assert_eq!(
        second["needs_verification"],
        json!(true),
        "the list says level 2, status-date says level 1: {body}"
    );
}

#[laravel::test]
async fn live_status_reports_no_data_instead_of_inventing_it(app: Application) {
    // Tests run with GFC_MAGMA_LIVE=false: an empty SIMULASI hub, no MAGMA requests.
    let response = app.get("/api/v1/gfc/live/status").await;
    response.assert_status(503);
    let body: Value = response.json();
    assert_eq!(body["ok"], json!(false), "{body}");
    assert_eq!(body["error"], json!("data MAGMA belum tersedia"), "{body}");
}

/// The endpoint must move from `503` to `200` on the *same* hub once the first
/// answer arrives: the `503` is not cached, and each request reads the hub's
/// current snapshot. We feed the fixture after the first (empty) poll so the
/// transition happens through the hub's own retry, without another `swap`.
#[laravel::test]
async fn live_status_transitions_from_503_to_200_on_the_same_hub(app: Application) {
    let source = FixtureSource::new();
    let config = HubConfig {
        // Only the status-date job gates the 503, so poll just that one, at the
        // minimum allowed interval, to keep the transition quick.
        schedule: vec![PollJob::new(JobKind::StatusDate, Duration::from_secs(3))],
        max_backoff: Duration::from_secs(1),
        ..HubConfig::default()
    };
    let hub = MagmaHub::start(source.clone(), config).expect("start hub");
    app.swap(hub);

    // No data yet: report 503 rather than inventing a status.
    app.get("/api/v1/gfc/live/status").await.assert_status(503);

    // Publish the official status into the same fixture the hub already owns.
    source.set_body("/api/v2/volcano/list/status-date", "application/json", STATUS_DATE);

    let mut body = Value::Null;
    for _ in 0..500 {
        body = app.get("/api/v1/gfc/live/status").await.json();
        if body["ok"] == json!(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    assert_eq!(body["ok"], json!(true), "never transitioned to 200: {body}");
    assert_eq!(body["mode"], json!("SIMULASI"), "{body}");
    assert_eq!(body["source"], json!(SIMULATION_SOURCE), "{body}");
    assert!(
        body["volcanoes"].as_array().is_some_and(|list| !list.is_empty()),
        "{body}"
    );
}
