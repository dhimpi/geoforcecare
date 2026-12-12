//! Contract tests for `GET /api/v1/gfc/sync`.
//!
//! Verifies that the response has the same JSON shape for LIVE and SIMULASI,
//! that the active mode comes from server configuration (never the client),
//! that modes never leak into each other, that expired alerts are excluded,
//! that revocation status is reported per authenticated device, and that each
//! served alert plus its 7 compact-EWS fragments verify cryptographically.
//!
//! Like `api.rs`, this needs `docker compose up -d db` with the committed
//! migrations applied and `PGSSLMODE=disable`. All scenarios run in a single
//! `#[laravel::test]` so the file shares one connection pool (see `api.rs`).

use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use gfc_protocol::reassemble_ews_fragments;
use gfc_trust::alert::{AlertMode, EWS_COMPACT_PAYLOAD_LEN, SignedAlert, verify_ews_payload};
use gfc_trust::cert::{DeviceCert, Ed25519Signer, P256TestSigner};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const TRIP_ID: [u8; 16] = [0xCC; 16];
const DEVICE_ID: [u8; 16] = [0xD1; 16];
const K_DEV: [u8; 16] = [0x77; 16];
const ADMIN_TOKEN: &str = "test-admin-token";

/// Dev receipt seed from `.env.testing` / `src/testing.rs`; the receipt signer
/// both signs `SignedAlert` and the compact-EWS payload.
const RECEIPT_SEED_HEX: &str = "3333333333333333333333333333333333333333333333333333333333333333";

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

fn receipt_public_key() -> [u8; 32] {
    let seed: [u8; 32] = unhex(RECEIPT_SEED_HEX)
        .as_slice()
        .try_into()
        .expect("receipt seed is 32 bytes");
    Ed25519Signer::from_seed(seed).expect("valid seed").public_key()
}

/// Serializes scenarios that share one PostgreSQL database.
fn db_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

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

/// Normalizes a JSON value to its shape: object keys (recursively) and the JSON
/// type of each value. Arrays collapse to the shape of their first element, so
/// two payloads with the same structure compare equal regardless of the data or
/// timestamps they carry.
fn shape_of(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, child) in map {
                out.insert(key.clone(), shape_of(child));
            }
            Value::Object(out)
        }
        Value::Array(items) => match items.first() {
            Some(first) => Value::Array(vec![shape_of(first)]),
            None => Value::Array(Vec::new()),
        },
        Value::String(_) => json!("string"),
        Value::Number(_) => json!("number"),
        Value::Bool(_) => json!("boolean"),
        Value::Null => json!("null"),
    }
}

async fn register_trip(app: &Application) -> Value {
    // The epoch span is generous so a delayed bundle still verifies.
    let epoch = gfc_protocol::epoch_of(now_secs());
    let body = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_key": K_DEV.to_vec(),
        "epoch_start": epoch.saturating_sub(2),
        "epoch_end": epoch + 2,
        "mode": "SIMULASI",
        "volcano_code": "MAR",
    });
    let response = app.post("/api/v1/gfc/trips/register").json(&body).await;
    response.assert_status(200);
    response.json()
}

async fn activate_device(app: &Application, relay: &P256TestSigner) -> DeviceCert {
    let body = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_id": DEVICE_ID.to_vec(),
        "p256_public_key": relay.public_key_bytes(),
        "kind": "relay",
    });
    let response = app.post("/api/v1/gfc/devices/activate").json(&body).await;
    response.assert_status(200);
    serde_json::from_value(response.json()["cert"].clone()).expect("certificate returned")
}

async fn issue_alert(app: &Application, alert_id: &str, mode: &str, signed_at: u64, ttl: u64) {
    let body = json!({
        "alert_id": alert_id,
        "mode": mode,
        "volcano_code": "MAR",
        "level_text": "Level II (Waspada)",
        "recommendation_text": "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.",
        "magma_published_at": signed_at,
        "gfc_fetched_at": signed_at,
        "gfc_signed_at": signed_at,
        "ttl_secs": ttl,
        "zone_ref": "zone-active-primary",
    });
    let response = app
        .post("/api/v1/gfc/alerts/issue")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(body)
        .await;
    response.assert_status(200);
}

/// Signs the `/v1/gfc/sync` request for `DEVICE_ID` at `timestamp`.
fn sync_signature(relay: &P256TestSigner, timestamp: u64) -> Vec<u8> {
    let mut message = Vec::with_capacity(29);
    message.extend_from_slice(b"GFC/v1/sync");
    message.extend_from_slice(&DEVICE_ID);
    message.extend_from_slice(&timestamp.to_be_bytes());
    relay.sign(&message).expect("sign sync request")
}

async fn sync(app: &Application, relay: &P256TestSigner, path: &str) -> Value {
    let timestamp = now_secs();
    let signature = sync_signature(relay, timestamp);
    let response = app
        .get(path)
        .header("x-gfc-device-id", hex(&DEVICE_ID))
        .header("x-gfc-timestamp", timestamp.to_string())
        .header("x-gfc-signature", hex(&signature))
        .await;
    response.assert_status(200);
    response.json()
}

/// Asserts every served alert in `body` verifies against the authority key and
/// its 7 fragments reassemble into a valid compact-EWS payload bound to the
/// alert's own content.
fn assert_alerts_verify(body: &Value, expected_mode: AlertMode) {
    let alerts = body["active_alerts"].as_array().expect("active_alerts array");
    let fragments = body["ews_fragments"].as_array().expect("ews_fragments array");
    assert_eq!(alerts.len(), fragments.len(), "one fragment set per alert");

    for (alert_value, fragment_set) in alerts.iter().zip(fragments) {
        let alert: SignedAlert = serde_json::from_value(alert_value.clone()).expect("SignedAlert");
        alert
            .verify(&receipt_public_key(), expected_mode, now_secs())
            .expect("alert signature and mode verify");
        assert_eq!(
            fragment_set["alert_id"],
            json!(alert.alert_id),
            "fragment set matches alert"
        );

        let chunks = fragment_set["fragments"].as_array().expect("fragment hex array");
        assert_eq!(chunks.len(), 7, "exactly 7 fragments per alert");
        let bytes: Vec<Vec<u8>> = chunks
            .iter()
            .map(|chunk| unhex(chunk.as_str().expect("fragment hex")))
            .collect();
        assert_eq!(fragment_set["fragment_len"], json!(11));
        for chunk in &bytes {
            assert_eq!(chunk.len(), 11, "each fragment is 11 bytes");
        }
        let payload: [u8; EWS_COMPACT_PAYLOAD_LEN] =
            reassemble_ews_fragments(&bytes).expect("reassemble 77-byte payload");

        let header = verify_ews_payload(&payload, &receipt_public_key())
            .expect("compact payload verifies against authority key");
        assert_eq!(header.mode, expected_mode);
        assert_eq!(
            header.alert_ref,
            alert.ews_compact_header().expect("compact header").alert_ref,
            "payload alert_ref binds the alert content"
        );
    }
}

#[laravel::test]
#[allow(clippy::await_holding_lock, clippy::too_many_lines)]
async fn sync_contract_is_consistent_across_modes(app: Application) {
    let _guard = db_lock();

    reset_db().await;
    register_trip(&app).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, &relay).await;

    let empty = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(empty["ok"], json!(true), "{empty}");
    assert_eq!(empty["mode"], json!("SIMULASI"), "{empty}");
    assert!(empty["server_time"].as_u64().is_some(), "{empty}");
    assert_eq!(empty["active_alerts"], json!([]), "{empty}");
    assert_eq!(empty["ews_fragments"], json!([]), "{empty}");
    assert!(empty["hazard_zones"].is_array(), "{empty}");
    assert_eq!(empty["revocation"]["device_status"], json!("ok"), "{empty}");
    assert_eq!(empty["revocation"]["seq_no"], Value::Null, "{empty}");
    assert_eq!(empty["revocation"]["list"], Value::Null, "{empty}");
    assert_eq!(empty["graph_version"], Value::Null, "{empty}");

    // Alerts: two active SIMULASI (newer first), one expired SIMULASI, one LIVE.
    let now = now_secs();
    issue_alert(&app, "sim-old", "SIMULASI", now - 600, 3600).await;
    issue_alert(&app, "sim-new", "SIMULASI", now, 3600).await;
    issue_alert(&app, "sim-expired", "SIMULASI", now - 7200, 60).await;
    issue_alert(&app, "live-1", "LIVE", now, 3600).await;

    let sim = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(sim["mode"], json!("SIMULASI"), "{sim}");
    assert_alerts_verify(&sim, AlertMode::Simulasi);

    let ids: Vec<&str> = sim["active_alerts"]
        .as_array()
        .expect("array")
        .iter()
        .map(|alert| alert["alert_id"].as_str().expect("id"))
        .collect();
    // Deterministic order (gfc_signed_at DESC) and no expired / LIVE leakage.
    assert_eq!(ids, vec!["sim-new", "sim-old"], "{sim}");
    assert!(!ids.contains(&"sim-expired"), "expired alert excluded: {sim}");
    assert!(!ids.contains(&"live-1"), "LIVE alert never leaks into SIMULASI: {sim}");

    // A client-supplied `mode=LIVE` must not promote a SIMULASI server.
    let forced = sync(&app, &relay, "/api/v1/gfc/sync?mode=LIVE").await;
    assert_eq!(forced["mode"], json!("SIMULASI"), "{forced}");
    let forced_ids: Vec<&str> = forced["active_alerts"]
        .as_array()
        .expect("array")
        .iter()
        .map(|alert| alert["alert_id"].as_str().expect("id"))
        .collect();
    assert!(!forced_ids.contains(&"live-1"), "{forced}");

    // A LIVE-configured application serves only LIVE alerts. The device
    // certificate verifies because both apps share the same trust seeds.
    let live_app = app::testing::configure()
        .with_env("GFC_OPERATING_MODE", "LIVE")
        .create();
    let live = live_app
        .scope(async || sync(&live_app, &relay, "/api/v1/gfc/sync").await)
        .await;
    assert_eq!(live["mode"], json!("LIVE"), "{live}");
    let live_ids: Vec<&str> = live["active_alerts"]
        .as_array()
        .expect("array")
        .iter()
        .map(|alert| alert["alert_id"].as_str().expect("id"))
        .collect();
    assert_eq!(live_ids, vec!["live-1"], "{live}");
    assert_alerts_verify(&live, AlertMode::Live);

    // Same JSON shape for both modes (keys and value types, times normalized).
    assert_eq!(shape_of(&sim), shape_of(&live), "LIVE and SIMULASI shapes differ");

    // Revoking the authenticated device is reported through `device_status`
    // instead of locking it out of its own trust state.
    let revoke = json!({
        "revoked_device_ids": [hex(&DEVICE_ID)],
        "revoked_trip_ids": [],
    });
    app.post("/api/v1/gfc/revocations/publish")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(revoke)
        .await
        .assert_status(200);

    let revoked = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(revoked["revocation"]["device_status"], json!("revoked"), "{revoked}");
    assert_eq!(revoked["revocation"]["seq_no"], json!(1), "{revoked}");
    assert!(revoked["revocation"]["list"].is_object(), "{revoked}");
    // Revocation does not alter the served alert shape.
    assert_eq!(
        shape_of(&revoked["active_alerts"]),
        shape_of(&sim["active_alerts"]),
        "{revoked}"
    );
}
