//! End-to-end integration tests against a real PostgreSQL/PostGIS database.
//!
//! These exercise the real handlers and repositories (no in-memory ledger), so
//! they need `docker compose up -d db` and a `DATABASE_URL` pointing at the
//! dedicated test database `gfc_web_test` (see `.env.testing`). `PGSSLMODE=disable`
//! is set there because the local PostgreSQL has no TLS.
//!
//! `testing::configure()` enables `refresh_database()`, so every `#[laravel::test]`
//! borrows an isolated slot database built from the committed migrations and rolls
//! it back on completion. Tests therefore need no manual cleanup and may run in
//! parallel.

mod support;

use std::time::{SystemTime, UNIX_EPOCH};

use gfc_exposure::OperationalMode;
use gfc_ledger::ingest::compute_bundle_digest;
use gfc_protocol::{BeaconFields, ObservationRecord, derive_trip_keys, encode, epoch_of, minute_of};
use gfc_trust::cert::{DeviceCert, P256TestSigner};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const TRIP_ID: [u8; 16] = [0xCC; 16];
const DEVICE_ID: [u8; 16] = [0xD1; 16];
const KRB_DEVICE_ID: [u8; 16] = [0xE2; 16];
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
        "transparency_log" => {
            db::query!("SELECT COUNT(*) AS n FROM transparency_log")
                .scalar::<i64>()
                .await
        }
        "audit_log" => db::query!("SELECT COUNT(*) AS n FROM audit_log").scalar::<i64>().await,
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
    let response = app
        .post("/api/v1/gfc/trips/register")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await;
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
        "kind": "hiker",
    });
    let response = app
        .post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await;
    response.assert_status(200);
    let value = response.json();
    serde_json::from_value(value["cert"].clone()).expect("certificate is returned")
}

/// Activates a `krb_resident` device (no trip) and returns the issued
/// certificate plus the raw response body.
async fn activate_krb_resident(
    app: &Application,
    device_id: [u8; 16],
    relay_p256: &P256TestSigner,
) -> (DeviceCert, Value) {
    let body = json!({
        "device_id": device_id.to_vec(),
        "p256_public_key": relay_p256.public_key_bytes(),
        "kind": "krb_resident",
    });
    let response = app
        .post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await;
    response.assert_status(200);
    let value = response.json();
    let cert = serde_json::from_value(value["cert"].clone()).expect("certificate is returned");
    (cert, value)
}

/// Signs a `/sync` request with the device's P-256 key and returns the headers.
fn sync_headers(device_id: &[u8; 16], relay: &P256TestSigner) -> (String, String, String) {
    let timestamp = now_secs();
    let mut message = Vec::new();
    message.extend_from_slice(b"GFC/v1/sync");
    message.extend_from_slice(device_id);
    message.extend_from_slice(&timestamp.to_be_bytes());
    let signature = relay.sign(&message).expect("sign sync request");
    (hex(device_id), timestamp.to_string(), hex(&signature))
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

/// LIVE alerts carry no official text: the server takes it from MAGMA. SIMULASI
/// alerts bring their own synthetic text.
fn alert_body(alert_id: &str, mode: &str) -> Value {
    let mut body = json!({
        "alert_id": alert_id,
        "mode": mode,
        "volcano_code": "MAR",
        "magma_published_at": now_secs(),
        "ttl_secs": 3600,
        "zone_ref": "zone-active-primary",
    });
    if mode != "LIVE" {
        body["level_text"] = json!("Level II (Waspada)");
        body["recommendation_text"] = json!("Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.");
    }
    body
}

/// Issues an alert as admin. LIVE swaps in a LIVE-mode fixture poller first, since
/// LIVE alerts can only be signed from MAGMA data.
async fn issue_alert(app: &Application, alert_id: &str, mode: &str) -> Value {
    if mode == "LIVE" {
        app.swap(support::live_hub().await);
    }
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

/// The public headcount route is throttled at 120 requests/minute per client
/// (guest → IP, `0.0.0.0` in tests). Each app owns its own memory cache, so this
/// count is isolated from every other test. The limiter refills continuously
/// (2 per second), so a few extra requests may pass while the loop runs; what
/// matters is that the first 120 pass and a `429` follows soon after.
#[laravel::test]
async fn public_route_returns_429_after_the_rate_limit(app: Application) {
    for _ in 0..120 {
        app.post("/api/v1/gfc/headcount")
            .json(json!({ "waypoints": [] }))
            .await
            .assert_status(200);
    }

    let mut limited = false;
    for _ in 0..20 {
        let response = app.post("/api/v1/gfc/headcount").json(json!({ "waypoints": [] })).await;
        if response.status() == 429 {
            limited = true;
            break;
        }
    }
    assert!(limited, "the limiter must answer 429 shortly after 120 requests");
}

#[laravel::test]
async fn every_route_is_throttled_and_small_bodies_are_capped(app: Application) {
    // The audit log reads the whole chain per call, so it has the tightest limit.
    for _ in 0..30 {
        app.get("/api/v1/gfc/audit/log").await.assert_status(200);
    }
    let mut limited = false;
    for _ in 0..10 {
        if app.get("/api/v1/gfc/audit/log").await.status() == 429 {
            limited = true;
            break;
        }
    }
    assert!(limited, "audit/log must answer 429 shortly after 30 requests");

    // Activation bodies are a few hundred bytes; 32 KB is refused before parsing.
    let oversized = json!({ "device_id": vec![0u8; 16], "padding": "x".repeat(32 * 1024) });
    app.post("/api/v1/gfc/devices/activate")
        .json(&oversized)
        .await
        .assert_status(413);
}

// Each scenario is its own `#[laravel::test]`, so `refresh_database` gives it an
// isolated, migrated slot that rolls back when the test ends. No hand-written
// cleanup is needed and the tests may run in parallel.

#[laravel::test]
async fn trip_registration_defaults_to_simulasi(app: Application) {
    let default = register_trip(&app, [0xC0; 16], None).await;
    assert_eq!(default["mode"], json!("SIMULASI"), "{default}");
    assert_eq!(count("trips").await, 1);
    let live_trip = register_trip(&app, [0xC1; 16], Some("LIVE")).await;
    assert_eq!(live_trip["mode"], json!("LIVE"), "{live_trip}");
    assert_eq!(count("trips").await, 2);
}

#[laravel::test]
async fn bundle_ingest_persists_dedups_and_issues_receipt(app: Application) {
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
}

#[laravel::test]
async fn issued_alerts_persist_and_serve_ews_fragments(app: Application) {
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

    // Re-issuing the same alert_id is refused (409) and writes nothing: no second
    // AlertSigned entry, and the stored fragments stay byte-for-byte the same.
    let log_entries = count("transparency_log").await;
    app.post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(alert_body("alert-live-1", "LIVE"))
        .await
        .assert_status(409);
    assert_eq!(count("transparency_log").await, log_entries);
    assert_eq!(count("signed_alerts").await, 1);
    let again = app.get("/api/v1/gfc/alerts/alert-live-1/fragments").await.json();
    assert_eq!(again["count"], json!(7), "{again}");
    assert_eq!(again["ews_alert_ref"], json!(alert_ref_hex), "{again}");
}

#[laravel::test]
async fn revocation_lists_are_cumulative_and_mark_rows_revoked(app: Application) {
    register_trip(&app, TRIP_ID, Some("SIMULASI")).await;
    let other_trip = [0xCD; 16];
    register_trip(&app, other_trip, Some("SIMULASI")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, TRIP_ID, DEVICE_ID, &relay).await;

    let publish = async |body: Value| {
        app.post("/api/v1/gfc/revocations/publish")
            .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
            .json(&body)
            .await
    };

    // List #1 revokes the device, list #2 names only the other trip.
    let first = publish(json!({"revoked_device_ids": [hex(&DEVICE_ID)], "revoked_trip_ids": []})).await;
    first.assert_status(200);
    let second = publish(json!({"revoked_device_ids": [], "revoked_trip_ids": [hex(&other_trip)]})).await;
    second.assert_status(200);
    let second = second.json();
    assert_eq!(second["revocation"]["seq_no"], json!(2), "{second}");
    let devices = second["revocation"]["revoked_device_ids"]
        .as_array()
        .expect("device ids");
    assert_eq!(
        devices.len(),
        1,
        "the device revoked by list #1 stays revoked: {second}"
    );
    let trips = second["revocation"]["revoked_trip_ids"].as_array().expect("trip ids");
    assert_eq!(trips.len(), 1, "{second}");

    // The rows activation reads are marked too, so the revoked trip cannot get
    // a new device and the revoked device cannot be re-activated.
    let revoked_trips = db::query!("SELECT COUNT(*) FROM trips WHERE revoked = TRUE")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or(0);
    assert_eq!(revoked_trips, 1);
    let revoked_devices = db::query!("SELECT COUNT(*) FROM devices WHERE revoked_at IS NOT NULL")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or(0);
    assert_eq!(revoked_devices, 1);
    let fresh = P256TestSigner::generate().expect("p256 key");
    let body = json!({
        "device_id": vec![0xD9u8; 16],
        "p256_public_key": fresh.public_key_bytes(),
        "trip_id": other_trip,
    });
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await
        .assert_status(403);

    // A stale explicit seq_no is a conflict, not a server error.
    publish(json!({"seq_no": 1, "revoked_device_ids": [], "revoked_trip_ids": []}))
        .await
        .assert_status(409);
}

#[laravel::test]
async fn ledger_and_audit_tables_refuse_update_and_delete(app: Application) {
    issue_alert(&app, "alert-append-only", "SIMULASI").await;
    assert!(count("transparency_log").await >= 1);
    assert!(count("audit_log").await >= 1);

    for statement in [
        db::query!("UPDATE transparency_log SET created_at = NOW()")
            .update()
            .await,
        db::query!("DELETE FROM transparency_log").delete().await,
        db::query!("UPDATE audit_log SET actor = 'someone else'").update().await,
        db::query!("DELETE FROM audit_log").delete().await,
    ] {
        let error = statement.expect_err("append-only tables refuse UPDATE and DELETE");
        assert!(error.to_string().contains("append-only"), "{error}");
    }

    // A second entry claiming the same predecessor would fork the chain.
    let fork = db::query!(
        r#"
        INSERT INTO transparency_log (prev_hash, entry, entry_hash)
        SELECT prev_hash, entry, entry_hash FROM transparency_log ORDER BY seq LIMIT 1
        "#
    )
    .insert()
    .await;
    assert!(fork.is_err(), "UNIQUE (prev_hash) refuses a forked entry");
}

#[laravel::test]
async fn alert_verify_accepts_valid_signature_and_rejects_tampering(app: Application) {
    let issued = issue_alert(&app, "alert-verify-1", "LIVE").await;
    let signed_alert_json = issued["signed_alert_json"]
        .as_str()
        .expect("signed_alert_json")
        .to_owned();
    let signer_key: Vec<u8> = issued["signer_public_key"]
        .as_array()
        .expect("signer_public_key")
        .iter()
        .map(|value| u8::try_from(value.as_u64().expect("byte")).expect("u8"))
        .collect();

    // The signed alert issued by the server verifies against the authority key.
    let verified = app
        .post("/api/v1/gfc/alerts/verify")
        .json(json!({
            "signed_alert_json": signed_alert_json.clone(),
            "signing_public_key": signer_key.clone(),
            "expected_mode": "LIVE",
            "now_unix": now_secs(),
        }))
        .await;
    verified.assert_status(200);
    let verified = verified.json();
    assert_eq!(verified["ok"], json!(true), "{verified}");
    assert_eq!(verified["verified"], json!(true), "{verified}");
    assert_eq!(verified["alert_id"], json!("alert-verify-1"), "{verified}");
    assert_eq!(verified["level_text"], json!("Level II (Waspada)"), "{verified}");

    // Changing the verbatim level text invalidates the Ed25519 signature.
    let mut tampered: Value = serde_json::from_str(&signed_alert_json).expect("parse alert");
    tampered["level_text"] = json!("Level IV (Awas)");
    let rejected = app
        .post("/api/v1/gfc/alerts/verify")
        .json(json!({
            "signed_alert_json": serde_json::to_string(&tampered).expect("serialize alert"),
            "signing_public_key": signer_key.clone(),
            "expected_mode": "LIVE",
            "now_unix": now_secs(),
        }))
        .await;
    rejected.assert_status(200);
    let rejected = rejected.json();
    assert_eq!(rejected["ok"], json!(false), "{rejected}");
    assert_eq!(rejected["verified"], json!(false), "{rejected}");

    // A structurally invalid body is also refused, not a 500.
    let malformed = app
        .post("/api/v1/gfc/alerts/verify")
        .json(json!({
            "signed_alert_json": "not json",
            "expected_mode": "LIVE",
            "now_unix": now_secs(),
        }))
        .await;
    malformed.assert_status(200);
    let malformed = malformed.json();
    assert_eq!(malformed["ok"], json!(false), "{malformed}");
    assert_eq!(malformed["error"], json!("invalid signed_alert_json"), "{malformed}");
}

#[laravel::test]
async fn ews_reassemble_rebuilds_seven_fragments_and_rejects_bad_shapes(app: Application) {
    let issued = issue_alert(&app, "alert-ews-1", "LIVE").await;
    let fragments: Vec<Vec<u8>> = issued["ews_fragments"]
        .as_array()
        .expect("ews_fragments")
        .iter()
        .map(|fragment| unhex(fragment.as_str().expect("fragment hex")))
        .collect();
    assert_eq!(fragments.len(), 7, "{issued}");
    let expected = unhex(issued["ews_payload_hex"].as_str().expect("ews_payload_hex"));
    assert_eq!(expected.len(), 77, "{issued}");

    // Seven 11-byte fragments reassemble into the exact 77-byte payload.
    let rebuilt = app
        .post("/api/v1/gfc/ews/reassemble")
        .json(json!({ "fragments": fragments.clone() }))
        .await;
    rebuilt.assert_status(200);
    let rebuilt = rebuilt.json();
    assert_eq!(rebuilt["ok"], json!(true), "{rebuilt}");
    assert_eq!(rebuilt["payload_len"], json!(77), "{rebuilt}");
    let payload: Vec<u8> = rebuilt["payload"]
        .as_array()
        .expect("payload")
        .iter()
        .map(|value| u8::try_from(value.as_u64().expect("byte")).expect("u8"))
        .collect();
    assert_eq!(payload, expected, "{rebuilt}");

    // Too few fragments are rejected.
    let short = app
        .post("/api/v1/gfc/ews/reassemble")
        .json(json!({ "fragments": fragments[..6].to_vec() }))
        .await;
    short.assert_status(200);
    let short = short.json();
    assert_eq!(short["ok"], json!(false), "{short}");

    // A fragment of the wrong length is rejected.
    let mut broken = fragments.clone();
    broken[3] = broken[3][..10].to_vec();
    let broken = app
        .post("/api/v1/gfc/ews/reassemble")
        .json(json!({ "fragments": broken }))
        .await;
    broken.assert_status(200);
    let broken = broken.json();
    assert_eq!(broken["ok"], json!(false), "{broken}");
}

#[laravel::test]
async fn admin_routes_require_token_and_keep_audit_chain(app: Application) {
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
}

/// Puts one `presence_current` row for a registered trip at `(lat, lon)`.
async fn place_hiker(trip_id: [u8; 16], mode: &str, lat: f64, lon: f64) {
    let trip = trip_id.to_vec();
    let now = i64::try_from(now_secs()).expect("time fits i64");
    db::query!(
        r#"
        INSERT INTO presence_current (trip_id, mode, last_seen, last_geom, flags)
        VALUES ({trip}, {mode}, {now}, ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326), 0)
        "#
    )
    .insert()
    .await
    .expect("insert presence");
}

/// Headcount counts the ledger projection of the requested mode only, with no
/// synthetic hikers, and defaults to SIMULASI.
#[laravel::test]
async fn headcount_counts_ledger_presence_per_mode_and_defaults_to_simulasi(app: Application) {
    app.swap(support::live_hub().await);
    // Just south of the MAR summit, inside 3 km: one LIVE hiker, two SIMULASI ones.
    register_trip(&app, [0x51; 16], Some("LIVE")).await;
    register_trip(&app, [0x52; 16], Some("SIMULASI")).await;
    register_trip(&app, [0x53; 16], Some("SIMULASI")).await;
    place_hiker([0x51; 16], "LIVE", -0.3840, 100.4736).await;
    place_hiker([0x52; 16], "SIMULASI", -0.3840, 100.4736).await;
    place_hiker([0x53; 16], "SIMULASI", -0.3841, 100.4737).await;

    let simulasi = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "mode": "SIMULASI", "waypoints": [] }))
        .await
        .json();
    assert_eq!(simulasi["mode"], json!("SIMULASI"), "{simulasi}");
    assert_eq!(simulasi["total_inside"], json!(2), "{simulasi}");

    let live = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "mode": "LIVE", "volcano_code": "MAR", "waypoints": [] }))
        .await
        .json();
    assert_eq!(live["mode"], json!("LIVE"), "{live}");
    assert_eq!(live["total_inside"], json!(1), "{live}");
    assert_eq!(
        live["recommendation_text"],
        json!(support::MAR_RECOMMENDATION),
        "{live}"
    );

    let default_headcount = app
        .post("/api/v1/gfc/headcount")
        .json(json!({ "waypoints": [] }))
        .await
        .json();
    assert_eq!(default_headcount["mode"], json!("SIMULASI"), "{default_headcount}");
}

/// LIVE booking checks use MAGMA's recommendation and summit for the requested
/// code, verbatim, and never a client text or the demo crater (review #2, #4).
#[laravel::test]
async fn live_booking_check_uses_magma_data_for_the_requested_volcano(app: Application) {
    // Without LIVE data (tests run a SIMULASI poller) LIVE is unavailable, not invented.
    app.post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "LIVE", "volcano_code": "MAR", "waypoints": [] }))
        .await
        .assert_status(503);

    app.swap(support::live_hub().await);
    let (summit_lat, summit_lon) = support::LIVE_SUMMIT;
    let through_summit = json!([
        { "lat": summit_lat - 0.05, "lon": summit_lon },
        { "lat": summit_lat + 0.05, "lon": summit_lon },
    ]);

    let blocked = app
        .post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "LIVE", "volcano_code": support::LIVE_CODE, "waypoints": through_summit }))
        .await;
    blocked.assert_status(200);
    let blocked: Value = blocked.json();
    assert_eq!(blocked["blocked_by_active_zone"], json!(true), "{blocked}");
    assert_eq!(
        blocked["recommendation_text"],
        json!(support::LIVE_RECOMMENDATION),
        "{blocked}"
    );
    assert_eq!(
        blocked["attribution"]["source"],
        json!("MAGMA Indonesia, PVMBG"),
        "{blocked}"
    );
    assert_eq!(
        blocked["attribution"]["level_text"],
        json!(support::LIVE_LEVEL_TEXT),
        "{blocked}"
    );
    assert_eq!(blocked["attribution"]["level_date"], json!("2026-12-09"), "{blocked}");
    assert_eq!(blocked["attribution"]["recommendation_kind"], json!("VAR"), "{blocked}");
    assert_eq!(
        blocked["attribution"]["disclaimer"],
        json!("Bukan kanal peringatan resmi PVMBG"),
        "{blocked}"
    );

    // The same route checked against MAR (far away) is not blocked: the centre
    // follows the code instead of a hard-coded crater.
    let elsewhere = app
        .post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "LIVE", "volcano_code": "MAR", "waypoints": through_summit }))
        .await
        .json();
    assert_eq!(elsewhere["blocked_by_active_zone"], json!(false), "{elsewhere}");

    app.post("/api/v1/gfc/booking/check")
        .json(json!({
            "mode": "LIVE",
            "volcano_code": support::LIVE_CODE,
            "recommendation_text": "radius 1 km dari kawah",
            "waypoints": [],
        }))
        .await
        .assert_status(400);
    app.post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "LIVE", "volcano_code": "ZZZ", "waypoints": [] }))
        .await
        .assert_status(404);
    app.post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "LIVE", "waypoints": [] }))
        .await
        .assert_status(400);

    // SIMULASI never speaks in MAGMA's name.
    let simulasi = app
        .post("/api/v1/gfc/booking/check")
        .json(json!({ "mode": "SIMULASI", "waypoints": through_summit }))
        .await
        .json();
    assert_eq!(
        simulasi["attribution"]["source"],
        json!(gfc_magma::SIMULATION_SOURCE),
        "{simulasi}"
    );
    assert_eq!(simulasi["attribution"]["watermark"], json!("SIMULASI"), "{simulasi}");
}

/// SIMULASI booking checks still evaluate the route against the demo zone, and
/// bad input is a `400` (moved here from handler unit tests, which cannot hold
/// the poller).
#[laravel::test]
async fn simulasi_booking_check_evaluates_routes_and_rejects_bad_input(app: Application) {
    let check = |body: Value| {
        let app = &app;
        async move { app.post("/api/v1/gfc/booking/check").json(body).await }
    };

    let inside: Value = check(json!({
        "mode": "SIMULASI",
        "waypoints": [{ "lat": -0.4100, "lon": 100.4736 }, { "lat": -0.3810, "lon": 100.4736 }],
    }))
    .await
    .json();
    assert_eq!(inside["blocked_by_active_zone"], json!(true), "{inside}");

    let outside: Value = check(json!({
        "waypoints": [{ "lat": -0.5000, "lon": 100.4736 }, { "lat": -0.5200, "lon": 100.4900 }],
    }))
    .await
    .json();
    assert_eq!(
        outside["mode"],
        json!("SIMULASI"),
        "blank mode never means LIVE: {outside}"
    );
    assert_eq!(outside["blocked_by_active_zone"], json!(false), "{outside}");

    check(json!({ "mode": "SIMLASI_TYPO", "waypoints": [] }))
        .await
        .assert_status(400);
    check(json!({ "mode": "SIMULASI", "waypoints": [{ "lat": 120.0, "lon": 100.4736 }] }))
        .await
        .assert_status(400);
}

/// LIVE alerts are signed only over MAGMA's own text; SIMULASI alerts may not
/// borrow MAGMA's name (review #2).
#[laravel::test]
async fn live_alerts_sign_magma_text_verbatim_and_refuse_edits(app: Application) {
    let issued = issue_alert(&app, "alert-live-verbatim", "LIVE").await;
    assert_eq!(
        issued["signed_alert"]["recommendation_text"],
        json!(support::MAR_RECOMMENDATION),
        "{issued}"
    );
    assert_eq!(
        issued["signed_alert"]["level_text"],
        json!(support::LIVE_LEVEL_TEXT),
        "{issued}"
    );
    assert_eq!(
        issued["signed_alert"]["source"],
        json!("MAGMA Indonesia, PVMBG"),
        "{issued}"
    );

    let mut edited = alert_body("alert-live-edited", "LIVE");
    edited["recommendation_text"] = json!("Masyarakat tidak diperbolehkan memasuki wilayah radius 5 km.");
    app.post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(edited)
        .await
        .assert_status(422);

    let mut same = alert_body("alert-live-same", "LIVE");
    same["recommendation_text"] = json!(support::MAR_RECOMMENDATION);
    app.post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(same)
        .await
        .assert_status(200);

    let mut borrowed = alert_body("alert-sim-borrowed", "SIMULASI");
    borrowed["source"] = json!("MAGMA Indonesia, PVMBG");
    app.post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(borrowed)
        .await
        .assert_status(400);
}

#[laravel::test]
async fn unactivated_and_revoked_relays_are_rejected(app: Application) {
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
}

#[laravel::test]
async fn sync_requires_valid_device_signature_and_serves_fragments(app: Application) {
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
}

/// Registration and activation need an operator or the trip's booking token, and
/// never overwrite an existing trip or another device's key (review #1).
#[laravel::test]
async fn registration_and_activation_require_authorization_and_never_overwrite(app: Application) {
    let registered = register_trip(&app, TRIP_ID, Some("LIVE")).await;
    let booking_token = registered["booking_token"]
        .as_str()
        .expect("booking token returned once")
        .to_owned();
    assert!(booking_token.len() >= 40, "{registered}");

    let epoch = epoch_of(now_secs());
    let takeover = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_key": vec![0x99u8; 16],
        "epoch_start": epoch,
        "epoch_end": epoch + 1,
        "mode": "SIMULASI",
        "volcano_code": "MAR",
    });
    app.post("/api/v1/gfc/trips/register")
        .json(&takeover)
        .await
        .assert_status(401);
    app.post("/api/v1/gfc/trips/register")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&takeover)
        .await
        .assert_status(409);
    let trip = TRIP_ID.to_vec();
    let mode: Option<String> = db::query!("SELECT mode FROM trips WHERE trip_id = {trip}")
        .scalar::<String>()
        .await
        .expect("mode query");
    assert_eq!(mode.as_deref(), Some("LIVE"), "an existing trip is never overwritten");

    let owner = P256TestSigner::generate().expect("p256 key");
    let attacker = P256TestSigner::generate().expect("p256 key");
    let hiker = |key: Vec<u8>, token: Option<&str>| {
        json!({
            "trip_id": TRIP_ID.to_vec(),
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key,
            "kind": "hiker",
            "booking_token": token,
        })
    };

    // No credential at all, a wrong booking token, or a wrong operator header
    // (which never falls back to the valid booking token in the body).
    app.post("/api/v1/gfc/devices/activate")
        .json(hiker(owner.public_key_bytes(), None))
        .await
        .assert_status(401);
    app.post("/api/v1/gfc/devices/activate")
        .json(hiker(owner.public_key_bytes(), Some("not-the-token")))
        .await
        .assert_status(403);
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", "Bearer wrong-token")
        .json(hiker(owner.public_key_bytes(), Some(&booking_token)))
        .await
        .assert_status(403);

    // The hiker's own device activates with its booking token...
    app.post("/api/v1/gfc/devices/activate")
        .json(hiker(owner.public_key_bytes(), Some(&booking_token)))
        .await
        .assert_status(200);
    // ...a second key cannot take the same device id, even with the token...
    app.post("/api/v1/gfc/devices/activate")
        .json(hiker(attacker.public_key_bytes(), Some(&booking_token)))
        .await
        .assert_status(409);
    // ...nor even as operator; the owner may re-activate with the same key.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(hiker(attacker.public_key_bytes(), None))
        .await
        .assert_status(409);
    app.post("/api/v1/gfc/devices/activate")
        .json(hiker(owner.public_key_bytes(), Some(&booking_token)))
        .await
        .assert_status(200);
    let device = DEVICE_ID.to_vec();
    let stored_key: Option<Vec<u8>> = db::query!("SELECT public_key FROM devices WHERE id = {device}")
        .scalar::<Vec<u8>>()
        .await
        .expect("key query");
    assert_eq!(stored_key, Some(owner.public_key_bytes()), "the owner's key is kept");

    // KRB residents are enrolled by an operator only.
    app.post("/api/v1/gfc/devices/activate")
        .json(json!({
            "device_id": KRB_DEVICE_ID.to_vec(),
            "p256_public_key": attacker.public_key_bytes(),
            "kind": "krb_resident",
        }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn activation_enforces_device_role_and_trip_rules(app: Application) {
    register_trip(&app, TRIP_ID, Some("SIMULASI")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    let key = relay.public_key_bytes();

    // Only "hiker" and "krb_resident" are accepted kinds.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": TRIP_ID.to_vec(),
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key.clone(),
            "kind": "admin",
        }))
        .await
        .assert_status(400);

    // hiker (the default) is trip-bound: an absent trip_id is a 400.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key.clone(),
        }))
        .await
        .assert_status(400);

    // An explicit hiker with an unknown trip is a 404.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": vec![0xABu8; 16],
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key.clone(),
            "kind": "hiker",
        }))
        .await
        .assert_status(404);

    // A krb_resident device must not carry a trip_id.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": TRIP_ID.to_vec(),
            "device_id": KRB_DEVICE_ID.to_vec(),
            "p256_public_key": key.clone(),
            "kind": "krb_resident",
        }))
        .await
        .assert_status(400);

    // A hiker with a live trip still activates.
    app.post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": TRIP_ID.to_vec(),
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key,
            "kind": "hiker",
        }))
        .await
        .assert_status(200);
}

#[laravel::test]
async fn krb_resident_activates_without_trip_and_syncs_ews(app: Application) {
    let relay = P256TestSigner::generate().expect("p256 key");
    let (certs, body) = activate_krb_resident(&app, KRB_DEVICE_ID, &relay).await;
    assert_eq!(body["ok"], json!(true), "{body}");
    assert_eq!(body["kind"], json!("krb_resident"), "{body}");
    assert!(body["trip_id"].is_null(), "no trip for a resident: {body}");

    // The stored row really has a NULL trip_id.
    let device_bytes = KRB_DEVICE_ID.as_slice();
    let null_trip = db::query!("SELECT (trip_id IS NULL) AS null_trip FROM devices WHERE id = {device_bytes}")
        .scalar::<bool>()
        .await
        .expect("device query")
        .expect("device row");
    assert!(null_trip, "krb_resident trip_id should be NULL");

    // A resident device pulls active alerts with their 7 compact-EWS fragments.
    issue_alert(&app, "alert-krb-sync", "SIMULASI").await;
    let (device_id, timestamp, signature) = sync_headers(&KRB_DEVICE_ID, &relay);
    let synced = app
        .get("/api/v1/gfc/sync")
        .header("x-gfc-device-id", device_id)
        .header("x-gfc-timestamp", timestamp)
        .header("x-gfc-signature", signature)
        .await
        .json();
    assert_eq!(synced["ok"], json!(true), "{synced}");
    assert_eq!(synced["mode"], json!("SIMULASI"), "{synced}");
    let alert = synced["active_alerts"]
        .as_array()
        .and_then(|alerts| alerts.iter().find(|alert| alert["alert_id"] == json!("alert-krb-sync")))
        .expect("krb_resident receives the active alert");
    assert_eq!(alert["alert_id"], json!("alert-krb-sync"), "{synced}");
    let fragments = synced["ews_fragments"]
        .as_array()
        .and_then(|items| items.iter().find(|item| item["alert_id"] == json!("alert-krb-sync")))
        .and_then(|item| item["fragments"].as_array())
        .expect("ews fragments present for the resident");
    assert_eq!(fragments.len(), 7, "{synced}");

    // A krb_resident device may relay a signed hiker bundle and get a receipt.
    register_trip(&app, TRIP_ID, Some("SIMULASI")).await;
    let raw = build_record(TRIP_ID, now_secs());
    let receipt = ingest_bundle(&app, &certs, &relay, 1, &raw).await;
    assert_eq!(receipt["ok"], json!(true), "{receipt}");
    assert_eq!(receipt["accepted_count"], json!(1), "{receipt}");
    assert_eq!(
        receipt["receipt"]["merkle_root"].as_array().map(Vec::len),
        Some(32),
        "resident relay receives a 32-byte Merkle root: {receipt}"
    );
}

#[laravel::test]
async fn battery_forecast_loads_observations_and_isolates_modes(app: Application) {
    register_trip(&app, TRIP_ID, Some("LIVE")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    let cert = activate_device(&app, TRIP_ID, DEVICE_ID, &relay).await;
    let raw = build_record(TRIP_ID, now_secs());
    ingest_bundle(&app, &cert, &relay, 1, &raw).await;

    let health = app.get("/api/v1/gfc/ml/health").await;
    health.assert_status(200);
    let health_json = health.json();
    assert_eq!(health_json["ok"], json!(true), "{health_json}");
    // Internal details (socket path, raw errors) stay in the server log.
    assert!(health_json.get("socket").is_none(), "{health_json}");
    assert!(health_json.get("error").is_none(), "{health_json}");

    // Reading a trip's history from the ledger is posko data: admin only.
    app.post("/api/v1/gfc/battery/forecast")
        .json(json!({ "trip_id": hex(&TRIP_ID), "mode": "LIVE" }))
        .await
        .assert_status(401);
    app.post("/api/v1/gfc/battery/forecast")
        .header("authorization", "Bearer wrong-token")
        .json(json!({ "trip_id": hex(&TRIP_ID), "mode": "LIVE" }))
        .await
        .assert_status(403);

    // A forecast from history the client sends itself stays public.
    let t0 = i64::try_from(now_secs()).expect("time fits i64") - 3_600;
    let own = app
        .post("/api/v1/gfc/battery/forecast")
        .json(json!({
            "mode": "SIMULASI",
            "history": [
                { "t_unix": t0, "level_pct": 80.0, "duty_mode_name": "Trek" },
                { "t_unix": t0 + 1_800, "level_pct": 76.0, "duty_mode_name": "Trek" },
            ],
        }))
        .await;
    own.assert_status(200);

    // SIMULASI query must never read LIVE observations.
    app.post("/api/v1/gfc/battery/forecast")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": hex(&TRIP_ID),
            "mode": "SIMULASI",
            "planned_duty_mode_names": ["Cadangan"],
            "horizon_minutes": 720,
        }))
        .await
        .assert_status(404);

    // Invalid request (missing both history and trip_id, or bad duty mode) -> 400.
    app.post("/api/v1/gfc/battery/forecast")
        .json(json!({ "mode": "SIMULASI" }))
        .await
        .assert_status(400);
    app.post("/api/v1/gfc/battery/forecast")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": hex(&TRIP_ID),
            "mode": "LIVE",
            "planned_duty_modes": [99],
        }))
        .await
        .assert_status(400);

    let cadangan = app
        .post("/api/v1/gfc/battery/forecast")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": hex(&TRIP_ID),
            "mode": "LIVE",
            "planned_duty_mode_names": ["Cadangan"],
            "horizon_minutes": 720,
        }))
        .await;
    cadangan.assert_status(200);
    let cadangan_json = cadangan.json();
    assert_eq!(cadangan_json["ok"], json!(true), "{cadangan_json}");
    assert_eq!(cadangan_json["mode"], json!("LIVE"), "{cadangan_json}");
    assert_eq!(cadangan_json["forecast"]["step_minutes"], json!(15), "{cadangan_json}");
    let cadangan_end = cadangan_json["forecast"]["p50"]
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(Value::as_f64)
        .expect("cadangan p50 curve");

    let burst = app
        .post("/api/v1/gfc/battery/forecast")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "trip_id": hex(&TRIP_ID),
            "mode": "LIVE",
            "planned_duty_mode_names": ["Burst"],
            "horizon_minutes": 720,
        }))
        .await;
    burst.assert_status(200);
    let burst_json = burst.json();
    let burst_end = burst_json["forecast"]["p50"]
        .as_array()
        .and_then(|arr| arr.last())
        .and_then(Value::as_f64)
        .expect("burst p50 curve");
    assert!(
        cadangan_end > burst_end,
        "Cadangan ({cadangan_end}) should preserve more battery than Burst ({burst_end})"
    );
}

#[laravel::test]
async fn battery_history_keeps_one_sample_per_beacon(app: Application) {
    let app = &app;
    register_trip(app, TRIP_ID, Some("LIVE")).await;
    let hiker = P256TestSigner::generate().expect("p256 key");
    let hiker_cert = activate_device(app, TRIP_ID, DEVICE_ID, &hiker).await;
    let resident = P256TestSigner::generate().expect("p256 key");
    let (resident_cert, _) = activate_krb_resident(app, KRB_DEVICE_ID, &resident).await;

    // The same beacon heard by two relays: two ledger rows, one battery sample.
    let now = now_secs();
    let raw = build_record(TRIP_ID, now);
    ingest_bundle(app, &hiker_cert, &hiker, 1, &raw).await;
    ingest_bundle(app, &resident_cert, &resident, 1, &raw).await;
    assert_eq!(count("presence_observations").await, 2);
    let history = app::repositories::observations::load_trip_battery_history(&TRIP_ID, OperationalMode::Live, 512)
        .await
        .expect("history loads");
    assert_eq!(history.len(), 1, "one beacon is one moment of the hiker's battery");

    // A different beacon (an earlier minute) is a second sample.
    ingest_bundle(app, &hiker_cert, &hiker, 2, &build_record(TRIP_ID, now - 120)).await;
    let history = app::repositories::observations::load_trip_battery_history(&TRIP_ID, OperationalMode::Live, 512)
        .await
        .expect("history loads");
    assert_eq!(history.len(), 2);
    assert!(history[0].rx_time < history[1].rx_time, "oldest first");
}

/// Puts one `presence_current` row in place directly, so the Posko SAR list can
/// be checked against known flags and times. The trip row must exist (FK).
async fn put_presence(trip_id: [u8; 16], mode: &str, last_seen: i64, flags: i16) {
    let trip = trip_id.to_vec();
    let battery: i16 = 4;
    db::query!(
        r#"
        INSERT INTO presence_current (trip_id, mode, last_seen, battery_level, flags)
        VALUES ({trip}, {mode}, {last_seen}, {battery}, {flags})
        "#
    )
    .insert()
    .await
    .unwrap_or_else(|error| panic!("insert presence_current: {error}"));
}

#[laravel::test]
async fn posko_sends_an_empty_responder_list_when_nobody_qualifies(app: Application) {
    app.get("/posko")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Posko/Index")
        .equals("mode", "SIMULASI")
        .has_count("responders", 0)
        .equals("alert_at", Value::Null)
        .equals("heuristic", true);
}

#[laravel::test]
async fn posko_lists_non_responders_by_priority_within_one_mode(app: Application) {
    const MOVING: i16 = 1 << 5;
    const SOS: i16 = 1 << 6;
    let quiet = [0xa1; 16]; // moving, last seen before the alert -> P2
    let sos = [0xb2; 16]; // SOS -> P1
    let fine = [0xc3; 16]; // moving, seen after the alert -> left out
    let live_sos = [0xd4; 16]; // SOS but in LIVE -> never on a SIMULASI page
    for trip in [quiet, sos, fine, live_sos] {
        register_trip(&app, trip, Some("SIMULASI")).await;
    }

    issue_alert(&app, "posko-sar-alert", "SIMULASI").await;
    let now = i64::try_from(now_secs()).unwrap_or(i64::MAX);
    put_presence(quiet, "SIMULASI", now - 120, MOVING).await;
    put_presence(sos, "SIMULASI", now, SOS).await;
    put_presence(fine, "SIMULASI", now + 600, MOVING).await;
    put_presence(live_sos, "LIVE", now, SOS).await;

    let page = app.get("/posko").await;
    page.assert_ok();
    let page = page.assert_inertia();
    page.component("Posko/Index")
        .equals("mode", "SIMULASI")
        .equals("heuristic", true)
        .has_count("responders", 2)
        .satisfies::<Option<u64>>("alert_at", |at| at.is_some_and(|at| at.abs_diff(now_secs()) < 120))
        .first("responders", |first| {
            first
                .equals("trip_id_hex", "b2".repeat(16))
                .equals("priority", "P1")
                .equals("reason", "SOS aktif, Tidak bergerak")
                .equals("sos", true)
                .equals("battery_level", 4)
                .etc()
        })
        .satisfies::<Vec<Value>>("responders", |list| {
            let second = &list[1];
            second["trip_id_hex"] == "a1".repeat(16)
                && second["priority"] == "P2"
                && second["reason"] == "Belum terlihat setelah peringatan"
                && second["moving"] == true
                && list
                    .iter()
                    .all(|r| r["trip_id_hex"] != "d4".repeat(16) && r["trip_id_hex"] != "c3".repeat(16))
        });
}
