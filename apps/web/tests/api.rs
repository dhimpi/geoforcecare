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

use std::time::{SystemTime, UNIX_EPOCH};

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
        "kind": "hiker",
    });
    let response = app.post("/api/v1/gfc/devices/activate").json(&body).await;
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
    let response = app.post("/api/v1/gfc/devices/activate").json(&body).await;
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

/// The public headcount route is throttled at 120 requests/minute per client
/// (guest → IP, `0.0.0.0` in tests). Because each app owns its own memory cache,
/// this count is isolated from every other test: the 121st request is the first
/// to get `429`.
#[laravel::test]
async fn public_route_returns_429_after_the_rate_limit(app: Application) {
    for _ in 0..120 {
        app.post("/api/v1/gfc/headcount")
            .json(json!({ "waypoints": [] }))
            .await
            .assert_status(200);
    }

    app.post("/api/v1/gfc/headcount")
        .json(json!({ "waypoints": [] }))
        .await
        .assert_status(429);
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

    // Re-issuing the same alert_id keeps exactly the original 7 fragments.
    issue_alert(&app, "alert-live-1", "LIVE").await;
    let again = app.get("/api/v1/gfc/alerts/alert-live-1/fragments").await.json();
    assert_eq!(again["count"], json!(7), "{again}");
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

#[laravel::test]
async fn headcount_isolates_modes_and_defaults_to_simulasi(app: Application) {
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

#[laravel::test]
async fn activation_enforces_device_role_and_trip_rules(app: Application) {
    register_trip(&app, TRIP_ID, Some("SIMULASI")).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    let key = relay.public_key_bytes();

    // Only "hiker" and "krb_resident" are accepted kinds.
    app.post("/api/v1/gfc/devices/activate")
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
        .json(json!({
            "device_id": DEVICE_ID.to_vec(),
            "p256_public_key": key.clone(),
        }))
        .await
        .assert_status(400);

    // An explicit hiker with an unknown trip is a 404.
    app.post("/api/v1/gfc/devices/activate")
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

    // SIMULASI query must never read LIVE observations.
    app.post("/api/v1/gfc/battery/forecast")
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
        .json(json!({
            "trip_id": hex(&TRIP_ID),
            "mode": "LIVE",
            "planned_duty_modes": [99],
        }))
        .await
        .assert_status(400);

    let cadangan = app
        .post("/api/v1/gfc/battery/forecast")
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
