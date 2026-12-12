//! End-to-end integration tests against a real PostgreSQL/PostGIS database.
//!
//! These exercise the real handlers and repositories (no in-memory ledger), so
//! they need `docker compose up -d db`, the schema applied (the committed
//! migrations), and a `DATABASE_URL` pointing at the PostGIS database.
//! `PGSSLMODE=disable` must be set (see `.env.testing`) because the local
//! PostgreSQL has no TLS.
//!
//! Every database scenario runs inside a single `#[laravel::test]` so the whole
//! file shares one [`Application`] and therefore one connection pool — opening a
//! fresh pool per test over the Docker Desktop Windows port proxy is what makes
//! connections reset/timed out. Between scenarios `reset_db` truncates the
//! mutable tables so each starts from the migrated schema.

use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use gfc_ledger::ingest::compute_bundle_digest;
use gfc_protocol::{BeaconFields, ObservationRecord, derive_trip_keys, encode, epoch_of, minute_of};
use gfc_trust::cert::{DeviceCert, P256TestSigner};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const TRIP_ID: [u8; 16] = [0xCC; 16];
const DEVICE_ID: [u8; 16] = [0xD1; 16];
const K_DEV: [u8; 16] = [0x77; 16];
const ADMIN_TOKEN: &str = "test-admin-token";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out
}

fn unhex(raw: &str) -> Vec<u8> {
    (0..raw.len() / 2)
        .map(|i| u8::from_str_radix(&raw[2 * i..2 * i + 2], 16).expect("valid hex"))
        .collect()
}

/// Serializes tests that share one PostgreSQL database, recovering from panics.
fn db_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Empties every mutable table so each scenario starts from the migrated schema.
async fn reset_db() {
    db::query!(
        "TRUNCATE trips, presence_observations, custody_receipts, signed_alerts, \
         alert_fragments, revocation_lists, magma_poll_state, audit_log, devices, \
         presence_current, transparency_log, rejected_observations RESTART IDENTITY CASCADE"
    )
    .statement()
    .await
    .expect("reset test database");
}

/// Counts rows in a known table (literal SQL per table, so the query macro
/// can parse it).
async fn count(table: &str) -> i64 {
    let row = match table {
        "trips" => db::query!("SELECT COUNT(*) AS n FROM trips").scalar::<i64>().await,
        "custody_receipts" => {
            db::query!("SELECT COUNT(*) AS n FROM custody_receipts")
                .scalar::<i64>()
                .await
        }
        "presence_observations" => {
            db::query!("SELECT COUNT(*) AS n FROM presence_observations")
                .scalar::<i64>()
                .await
        }
        "signed_alerts" => {
            db::query!("SELECT COUNT(*) AS n FROM signed_alerts")
                .scalar::<i64>()
                .await
        }
        other => panic!("unknown table {other}"),
    };
    row.expect("count query").unwrap_or(0)
}

/// Registers a trip and returns the parsed response body.
async fn register_trip(app: &Application, trip_id: [u8; 16], mode: Option<&str>) -> Value {
    let epoch = epoch_of(now_secs());
    let body = json!({
        "trip_id": trip_id.to_vec(),
        "device_key": K_DEV.to_vec(),
        "epoch_start": epoch.saturating_sub(2),
        "epoch_end": epoch + 2,
        "mode": mode,
        "volcano_code": "MAR",
    });
    let response = app.post("/api/v1/gfc/trips/register").json(&body).await;
    response.assert_status(200);
    response.json()
}

/// Activates a relay device for `trip_id` and returns the issued certificate.
async fn activate_device(
    app: &Application,
    trip_id: [u8; 16],
    device_id: [u8; 16],
    relay_p256: &P256TestSigner,
) -> DeviceCert {
    let body = json!({
        "trip_id": trip_id.to_vec(),
        "device_id": device_id.to_vec(),
        "p256_public_key": relay_p256.public_key_bytes(),
        "kind": "relay",
    });
    let response = app.post("/api/v1/gfc/devices/activate").json(&body).await;
    response.assert_status(200);
    let value = response.json();
    serde_json::from_value(value["cert"].clone()).expect("certificate is returned")
}

/// Builds a single 27-byte observation record for the relay's current time.
fn build_record(trip_id: [u8; 16], now: u64) -> [u8; 27] {
    let season = derive_trip_keys(&K_DEV, &trip_id);
    let epoch = epoch_of(now);
    let minute = minute_of(now);
    let fields = BeaconFields::new(12, 30, 6, minute)
        .expect("valid beacon fields")
        .with_moving(true);
    let beacon = encode(&season, epoch, &fields);
    ObservationRecord {
        beacon,
        rx_time: u32::try_from(now).expect("current time fits u32"),
        rx_lat_e7: -81_077_000,
        rx_lon_e7: 1_129_220_000,
        rssi: -72,
        flags: 0,
    }
    .to_bytes()
}

async fn ingest_bundle(
    app: &Application,
    cert: &DeviceCert,
    relay_p256: &P256TestSigner,
    batch_seq: u64,
    raw: &[u8],
) -> Value {
    let digest = compute_bundle_digest(&cert.device_id, batch_seq, raw);
    let signature = relay_p256.sign(&digest).expect("sign bundle");
    let body = json!({
        "relay_cert_json": serde_json::to_string(cert).expect("serialize cert"),
        "batch_seq": batch_seq,
        "raw_records": raw.to_vec(),
        "relay_signature": signature,
    });
    let response = app.post("/api/v1/gfc/bundles").json(&body).await;
    response.assert_status(200);
    response.json()
}

fn alert_body(alert_id: &str, mode: &str) -> Value {
    json!({
        "alert_id": alert_id,
        "mode": mode,
        "volcano_code": "MAR",
        "level_text": "Level II (Waspada)",
        "recommendation_text": "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.",
        "magma_published_at": now_secs(),
        "gfc_fetched_at": now_secs(),
        "gfc_signed_at": now_secs(),
        "ttl_secs": 3600,
        "zone_ref": "zone-active-primary",
    })
}

async fn issue_alert(app: &Application, alert_id: &str, mode: &str) -> Value {
    let response = app
        .post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(alert_body(alert_id, mode))
        .await;
    response.assert_status(200);
    response.json()
}

#[laravel::test]
async fn the_api_reports_laravels_version(app: Application) {
    app.get("/api/version")
        .await
        .assert_ok()
        .assert_json(json!({ "laravel": laravel::VERSION }));
}

/// All PostgreSQL-backed scenarios, run sequentially on a single application and
/// connection pool. `reset_db` empties the mutable tables before each scenario.
///
/// The guard is a plain `std::sync::Mutex` and is intentionally held across
/// `await` points: it serializes every scenario against the one shared database.
/// (An async mutex is unnecessary — there is no concurrent work inside a test.)
#[laravel::test]
#[allow(clippy::await_holding_lock)]
async fn gfc_api_persists_to_postgres_and_enforces_trust(app: Application) {
    let _guard = db_lock();

    // 1. Trip registration persists and defaults to SIMULASI.
    reset_db().await;
    let default = register_trip(&app, [0xC0; 16], None).await;
    assert_eq!(default["mode"], json!("SIMULASI"), "{default}");
    assert_eq!(count("trips").await, 1);
    let live_trip = register_trip(&app, [0xC1; 16], Some("LIVE")).await;
    assert_eq!(live_trip["mode"], json!("LIVE"), "{live_trip}");
    assert_eq!(count("trips").await, 2);

    // 2. Bundle ingest persists, dedups, and issues a custody receipt.
    reset_db().await;
    register_trip(&app, TRIP_ID, Some("LIVE")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    let cert = activate_device(&app, TRIP_ID, DEVICE_ID, &relay).await;
    let raw = build_record(TRIP_ID, now_secs());

    let first = ingest_bundle(&app, &cert, &relay, 1, &raw).await;
    assert_eq!(first["ok"], json!(true), "{first}");
    assert_eq!(first["mode"], json!("LIVE"), "{first}");
    assert_eq!(first["accepted_count"], json!(1), "{first}");
    assert_eq!(first["newly_inserted"], json!(1), "{first}");
    assert_eq!(first["idempotent_replays"], json!(0), "{first}");
    assert_eq!(first["receipt"]["accepted_count"], json!(1), "{first}");
    assert_eq!(count("custody_receipts").await, 1);

    // Re-uploading the identical bundle inserts no new rows but yields the same
    // Merkle root (deterministic receipt over the accepted observation ids).
    let second = ingest_bundle(&app, &cert, &relay, 1, &raw).await;
    assert_eq!(second["newly_inserted"], json!(0), "{second}");
    assert_eq!(second["idempotent_replays"], json!(1), "{second}");
    assert_eq!(
        second["receipt"]["merkle_root"], first["receipt"]["merkle_root"],
        "{second}"
    );
    assert_eq!(count("presence_observations").await, 1);
    assert_eq!(count("custody_receipts").await, 1);

    // 3. Issued alerts are persisted and returned by the active-alert feed.
    reset_db().await;
    let issued = issue_alert(&app, "alert-live-1", "LIVE").await;
    assert_eq!(issued["ok"], json!(true), "{issued}");
    assert_eq!(count("signed_alerts").await, 1);

    let active = app
        .get("/api/v1/gfc/alerts/active?mode=LIVE&volcano_code=MAR")
        .await
        .json();
    assert_eq!(active["ok"], json!(true), "{active}");
    assert!(
        active["count"].as_u64().unwrap_or(0) >= 1,
        "LIVE alert should be active: {active}"
    );
    let items = active["alerts"].as_array().expect("alerts array");
    assert!(
        items.iter().any(|item| item["alert_id"] == json!("alert-live-1")),
        "issued alert appears in the active list: {active}"
    );

    // 3b. Compact EWS fragments (ADR-0005) are stored on issue, served per alert,
    // and reassemble into a 77-byte payload signed by the authority.
    let fragments = issued["ews_fragments"].as_array().expect("fragments in issue response");
    assert_eq!(fragments.len(), 7, "{issued}");
    let alert_ref_hex = issued["ews_alert_ref"].as_str().expect("alert_ref hex");

    let served = app.get("/api/v1/gfc/alerts/alert-live-1/fragments").await;
    served.assert_status(200);
    let served = served.json();
    assert_eq!(served["count"], json!(7), "{served}");
    assert_eq!(served["ews_alert_ref"], json!(alert_ref_hex), "{served}");

    let mut payload = [0u8; 77];
    for (idx, fragment) in fragments.iter().enumerate() {
        let bytes = unhex(fragment.as_str().expect("fragment hex"));
        payload[idx * 11..idx * 11 + 11].copy_from_slice(&bytes);
    }
    let signer_key: Vec<u8> = issued["signer_public_key"]
        .as_array()
        .expect("signer key")
        .iter()
        .map(|value| u8::try_from(value.as_u64().expect("byte")).expect("u8"))
        .collect();
    let signer_key: [u8; 32] = signer_key.as_slice().try_into().expect("32-byte key");
    let header = gfc_trust::alert::verify_ews_payload(&payload, &signer_key)
        .expect("compact payload verifies against authority key");
    assert_eq!(header.mode, gfc_trust::alert::AlertMode::Live);
    assert_eq!(&header.volcano_code, b"MAR");

    // Re-issuing the same alert_id keeps exactly the original 7 fragments.
    issue_alert(&app, "alert-live-1", "LIVE").await;
    let again = app.get("/api/v1/gfc/alerts/alert-live-1/fragments").await.json();
    assert_eq!(again["count"], json!(7), "{again}");

    // The live feed now serves the stored LIVE alert instead of "no data".
    app.get("/api/v1/gfc/live/volcanoes").await.assert_status(200);

    // 4. Admin routes require a token and keep a valid audit chain.
    reset_db().await;
    app.post("/api/v1/gfc/alerts/issue")
        .json(alert_body("alert-no-token", "LIVE"))
        .await
        .assert_status(401);

    app.post("/api/v1/gfc/alerts/issue")
        .header("authorization", "Bearer wrong-token")
        .json(alert_body("alert-bad-token", "LIVE"))
        .await
        .assert_status(403);

    issue_alert(&app, "alert-authorized", "LIVE").await;

    let audit = app.get("/api/v1/gfc/audit/log").await.json();
    assert_eq!(audit["ok"], json!(true), "{audit}");
    assert_eq!(audit["chain_valid"], json!(true), "{audit}");
    assert!(
        audit["entries"].as_array().map(Vec::len).unwrap_or(0) >= 1,
        "an alert should append a transparency entry: {audit}"
    );

    // 5. Headcount isolates LIVE and SIMULASI, and defaults to SIMULASI.
    reset_db().await;
    let simulasi = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "mode": "SIMULASI", "waypoints": [] }))
        .await
        .json();
    assert_eq!(simulasi["mode"], json!("SIMULASI"), "{simulasi}");
    assert_eq!(simulasi["total_inside"], json!(1), "{simulasi}");

    let live = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "mode": "LIVE", "waypoints": [] }))
        .await
        .json();
    assert_eq!(live["mode"], json!("LIVE"), "{live}");
    assert_eq!(live["total_inside"], json!(1), "{live}");

    let default_headcount = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "waypoints": [] }))
        .await
        .json();
    assert_eq!(default_headcount["mode"], json!("SIMULASI"), "{default_headcount}");

    // 6. Unactivated and revoked relays are rejected.
    reset_db().await;
    register_trip(&app, TRIP_ID, Some("LIVE")).await;
    let relay = P256TestSigner::generate().expect("p256 key");

    let activated = activate_device(&app, TRIP_ID, DEVICE_ID, &relay).await;
    let mut forged = activated.clone();
    forged.device_id = [0xEE; 16];
    let raw = build_record(TRIP_ID, now_secs());
    let digest = compute_bundle_digest(&forged.device_id, 9, &raw);
    let signature = relay.sign(&digest).expect("sign");
    let body = json!({
        "relay_cert_json": serde_json::to_string(&forged).expect("serialize"),
        "batch_seq": 9,
        "raw_records": raw.to_vec(),
        "relay_signature": signature,
    });
    app.post("/api/v1/gfc/bundles").json(&body).await.assert_status(403);

    // Publishing a revocation that names the device blocks later bundles.
    let revoke = json!({
        "revoked_device_ids": [hex(&DEVICE_ID)],
        "revoked_trip_ids": [],
    });
    app.post("/api/v1/gfc/revocations/publish")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&revoke)
        .await
        .assert_status(200);

    let later = build_record(TRIP_ID, now_secs());
    let digest = compute_bundle_digest(&activated.device_id, 10, &later);
    let signature = relay.sign(&digest).expect("sign");
    let body = json!({
        "relay_cert_json": serde_json::to_string(&activated).expect("serialize"),
        "batch_seq": 10,
        "raw_records": later.to_vec(),
        "relay_signature": signature,
    });
    app.post("/api/v1/gfc/bundles").json(&body).await.assert_status(403);

    // 7. Sync requires a valid device signature.
    reset_db().await;
    register_trip(&app, TRIP_ID, Some("SIMULASI")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, TRIP_ID, DEVICE_ID, &relay).await;

    // No signature headers → unauthorized.
    app.get("/api/v1/gfc/sync?mode=SIMULASI").await.assert_status(401);

    let timestamp = now_secs();
    let mut message = Vec::new();
    message.extend_from_slice(b"GFC/v1/sync");
    message.extend_from_slice(&DEVICE_ID);
    message.extend_from_slice(&timestamp.to_be_bytes());
    let signature = relay.sign(&message).expect("sign sync request");

    let body = app
        .get("/api/v1/gfc/sync?mode=SIMULASI")
        .header("x-gfc-device-id", hex(&DEVICE_ID))
        .header("x-gfc-timestamp", timestamp.to_string())
        .header("x-gfc-signature", hex(&signature))
        .await
        .json();
    assert_eq!(body["ok"], json!(true), "{body}");
    assert_eq!(body["mode"], json!("SIMULASI"), "{body}");
    assert!(body["server_time"].as_u64().is_some(), "{body}");

    // A SIMULASI alert appears in sync with its 7 compact-EWS fragments.
    issue_alert(&app, "alert-sim-sync", "SIMULASI").await;
    let synced = app
        .get("/api/v1/gfc/sync")
        .header("x-gfc-device-id", hex(&DEVICE_ID))
        .header("x-gfc-timestamp", timestamp.to_string())
        .header("x-gfc-signature", hex(&signature))
        .await
        .json();
    assert_eq!(synced["ok"], json!(true), "{synced}");
    assert_eq!(synced["mode"], json!("SIMULASI"), "{synced}");
    assert_eq!(
        synced["active_alerts"][0]["alert_id"],
        json!("alert-sim-sync"),
        "{synced}"
    );
    assert_eq!(
        synced["ews_fragments"][0]["fragments"].as_array().map(Vec::len),
        Some(7),
        "{synced}"
    );
    assert_eq!(synced["revocation"]["device_status"], json!("ok"), "{synced}");
    assert!(synced["hazard_zones"].is_array(), "{synced}");
    assert!(synced["regions"].is_array(), "{synced}");

    // 8. Live feed reports no data instead of fabricating when empty.
    reset_db().await;
    let empty = app.get("/api/v1/gfc/live/volcanoes").await;
    empty.assert_status(503);
    let empty = empty.json();
    assert_eq!(empty["ok"], json!(false), "{empty}");
    assert_eq!(empty["error"], json!("data MAGMA belum tersedia"), "{empty}");
}
