//! Contract tests for `GET /api/v1/gfc/sync`.
//!
//! Verifies that the response has the same JSON shape for LIVE and SIMULASI,
//! that the active mode comes from server configuration (never the client),
//! that modes never leak into each other, that expired alerts are excluded,
//! that revocation status is reported per authenticated device, and that each
//! served alert plus its 7 compact-EWS fragments verify cryptographically.
//!
//! Like `api.rs`, this needs `docker compose up -d db` and the dedicated test
//! database `gfc_web_test` (see `.env.testing`). Each `#[laravel::test]` gets an
//! isolated slot database, rolled back on completion.

mod support;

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
    let response = app
        .post("/api/v1/gfc/trips/register")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await;
    response.assert_status(200);
    response.json()
}

async fn activate_device(app: &Application, relay: &P256TestSigner) -> DeviceCert {
    let body = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_id": DEVICE_ID.to_vec(),
        "p256_public_key": relay.public_key_bytes(),
        "kind": "hiker",
    });
    let response = app
        .post("/api/v1/gfc/devices/activate")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(&body)
        .await;
    response.assert_status(200);
    serde_json::from_value(response.json()["cert"].clone()).expect("certificate returned")
}

/// Seeds one official zone per mode so `hazard_zones` exercises real rows and
/// mode isolation. The zone text mirrors an official MAGMA recommendation
/// verbatim. No trail-graph data exists in the schema, so `graph_version` stays
/// null (see the assertion below) — we do not invent a table to make it pass.
async fn seed_zones() {
    db::query!(
        r#"
        INSERT INTO zones
            (id, mode, source, volcano_code, level_text, recommendation_text,
             parse_confidence, magma_published_at, fetched_at)
        VALUES
            ('00000000-0000-0000-0000-000000000001'::uuid, 'SIMULASI',
             'MAGMA Indonesia, PVMBG', 'MAR', 'Level II (Waspada)',
             'Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.',
             'high', 0, 0),
            ('00000000-0000-0000-0000-000000000002'::uuid, 'LIVE',
             'MAGMA Indonesia, PVMBG', 'MAR', 'Level II (Waspada)',
             'Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.',
             'high', 0, 0)
        "#
    )
    .insert()
    .await
    .expect("seed zones");
}

fn alert_ids(body: &Value) -> Vec<String> {
    body["active_alerts"]
        .as_array()
        .expect("array")
        .iter()
        .map(|alert| alert["alert_id"].as_str().expect("id").to_owned())
        .collect()
}

/// Issues an alert as admin. SIMULASI alerts carry synthetic text and replay
/// times; LIVE alerts take text and times from a LIVE-mode fixture poller.
async fn issue_alert(app: &Application, alert_id: &str, mode: &str, signed_at: u64, ttl: u64, volcano_code: &str) {
    let mut body = json!({
        "alert_id": alert_id,
        "mode": mode,
        "volcano_code": volcano_code,
        "magma_published_at": signed_at,
        "ttl_secs": ttl,
        "zone_ref": "zone-active-primary",
    });
    if mode == "LIVE" {
        app.swap(support::live_hub().await);
    } else {
        body["level_text"] = json!("Level II (Waspada)");
        body["recommendation_text"] = json!("Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km.");
        body["gfc_fetched_at"] = json!(signed_at);
        body["gfc_signed_at"] = json!(signed_at);
    }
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

/// Application factory for the LIVE operating mode. `#[laravel::test]` builds
/// every test in its own isolated, migrated database slot, so the mode has to be
/// chosen per test via the `app = ...` argument rather than by constructing a
/// second application inside a test (which would get a separate slot).
fn live_mode_app() -> Application {
    app::testing::configure()
        .with_env("GFC_OPERATING_MODE", "LIVE")
        .create()
}

/// Asserts the `/sync` body carries the full, mode-independent contract shape:
/// the exact top-level keys and the JSON type of each. Running this for both
/// LIVE and SIMULASI proves the two modes never diverge in shape.
fn assert_sync_shape(body: &Value) {
    let object = body.as_object().expect("sync body is an object");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "active_alerts",
            "ews_fragments",
            "graph_version",
            "hazard_zones",
            "mode",
            "ok",
            "regions",
            "revocation",
            "server_time",
            "signer_public_key_hex",
        ],
        "unexpected top-level keys: {body}"
    );
    assert_eq!(body["ok"], json!(true), "{body}");
    assert!(body["server_time"].is_u64(), "{body}");
    assert!(body["mode"].is_string(), "{body}");
    assert!(body["active_alerts"].is_array(), "{body}");
    assert!(body["ews_fragments"].is_array(), "{body}");
    assert!(body["hazard_zones"].is_array(), "{body}");
    assert!(body["regions"].is_array(), "{body}");
    assert!(body["graph_version"].is_null(), "{body}");
    assert!(body["revocation"].is_object(), "{body}");
    // The alert signer (receipt/EWS key, not the root key) travels with every
    // sync so offline phones can verify `SignedAlert`.
    assert_eq!(
        body["signer_public_key_hex"],
        json!(hex(&receipt_public_key())),
        "{body}"
    );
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
async fn sync_contract_is_consistent_across_modes(app: Application) {
    register_trip(&app).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, &relay).await;
    seed_zones().await;

    let empty = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(empty["ok"], json!(true), "{empty}");
    assert_eq!(empty["mode"], json!("SIMULASI"), "{empty}");
    assert!(empty["server_time"].as_u64().is_some(), "{empty}");
    assert_eq!(empty["active_alerts"], json!([]), "{empty}");
    assert_eq!(empty["ews_fragments"], json!([]), "{empty}");

    // Only the SIMULASI zone is served, with its official attribution intact.
    let zones = empty["hazard_zones"].as_array().expect("hazard_zones array");
    assert_eq!(zones.len(), 1, "only the SIMULASI zone is served: {empty}");
    assert_eq!(zones[0]["mode"], json!("SIMULASI"), "{empty}");
    assert_eq!(zones[0]["volcano_code"], json!("MAR"), "{empty}");
    assert_eq!(zones[0]["source"], json!("MAGMA Indonesia, PVMBG"), "{empty}");
    assert!(
        zones[0]["recommendation_text"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "{empty}"
    );

    assert_eq!(empty["revocation"]["device_status"], json!("ok"), "{empty}");
    assert_eq!(empty["revocation"]["seq_no"], Value::Null, "{empty}");
    assert_eq!(empty["revocation"]["list"], Value::Null, "{empty}");
    // No trail graph has been released yet, so the field is present but null.
    // There is no source for a real version, so the contract reports null until
    // one exists rather than inventing schema purely to populate it.
    assert_eq!(empty["graph_version"], Value::Null, "{empty}");

    // Alerts: two active SIMULASI (newer first), one expired SIMULASI, one LIVE.
    let now = now_secs();
    issue_alert(&app, "sim-old", "SIMULASI", now - 600, 3600, "MAR").await;
    issue_alert(&app, "sim-new", "SIMULASI", now, 3600, "MAR").await;
    issue_alert(&app, "sim-expired", "SIMULASI", now - 7200, 60, "MAR").await;
    issue_alert(&app, "live-1", "LIVE", now, 3600, "MAR").await;

    let sim = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(sim["mode"], json!("SIMULASI"), "{sim}");
    assert_sync_shape(&sim);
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

#[laravel::test(app = live_mode_app)]
async fn live_app_serves_only_live_alerts_and_zones(app: Application) {
    register_trip(&app).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, &relay).await;
    seed_zones().await;

    let now = now_secs();
    issue_alert(&app, "live-1", "LIVE", now, 3600, "MAR").await;
    issue_alert(&app, "sim-1", "SIMULASI", now, 3600, "MAR").await;

    let live = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(live["mode"], json!("LIVE"), "{live}");
    assert_sync_shape(&live);
    assert_alerts_verify(&live, AlertMode::Live);
    assert_eq!(alert_ids(&live), vec!["live-1"], "{live}");

    // Zones are isolated by mode too: LIVE serves only the LIVE zone.
    let zones = live["hazard_zones"].as_array().expect("hazard_zones array");
    assert_eq!(zones.len(), 1, "only the LIVE zone is served: {live}");
    assert_eq!(zones[0]["mode"], json!("LIVE"), "{live}");
    assert_eq!(zones[0]["id"], json!("00000000-0000-0000-0000-000000000002"), "{live}");

    // A client-supplied `mode=SIMULASI` must not demote a LIVE server.
    let forced = sync(&app, &relay, "/api/v1/gfc/sync?mode=SIMULASI").await;
    assert_eq!(forced["mode"], json!("LIVE"), "{forced}");
    assert_eq!(alert_ids(&forced), vec!["live-1"], "{forced}");
}

#[laravel::test]
async fn sync_filters_alerts_by_volcano_code(app: Application) {
    register_trip(&app).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, &relay).await;

    let now = now_secs();
    issue_alert(&app, "sim-mar", "SIMULASI", now, 3600, "MAR").await;
    issue_alert(&app, "sim-smr", "SIMULASI", now - 10, 3600, "SMR").await;

    // Without a filter both volcanoes are served, newest first.
    let all = sync(&app, &relay, "/api/v1/gfc/sync").await;
    assert_eq!(alert_ids(&all), vec!["sim-mar", "sim-smr"], "{all}");

    // `?volcano_code=smr` narrows the feed to a single volcano (case-sensitive).
    let filtered = sync(&app, &relay, "/api/v1/gfc/sync?volcano_code=SMR").await;
    assert_eq!(alert_ids(&filtered), vec!["sim-smr"], "{filtered}");

    // An empty/whitespace filter is treated as no filter.
    let blank = sync(&app, &relay, "/api/v1/gfc/sync?volcano_code=%20").await;
    assert_eq!(alert_ids(&blank), vec!["sim-mar", "sim-smr"], "{blank}");
}

/// Sends a `/sync` request with the given headers and asserts the status code
/// plus the machine-readable error body (`ok: false`, exact `error` message).
async fn assert_sync_error(app: &Application, expected: u16, headers: &[(&str, &str)], message: &str) {
    let mut request = app.get("/api/v1/gfc/sync");
    for (key, value) in headers {
        request = request.header(key, value);
    }
    let response = request.await;
    response.assert_status(expected);
    let body = response.json();
    assert_eq!(body["ok"], json!(false), "{body}");
    assert_eq!(body["error"], json!(message), "{body}");
}

/// Every documented rejection path is exercised: 401 for missing/invalid
/// credentials or clock skew, 400 for malformed headers, and 403 when the
/// device is not activated. The contract (`docs/contracts/api.md`) fixes both
/// the status code and the exact message for each case.
#[laravel::test]
async fn sync_rejects_malformed_and_unauthorized_requests(app: Application) {
    register_trip(&app).await;
    let relay = P256TestSigner::generate().expect("p256 key");
    activate_device(&app, &relay).await;

    let device = hex(&DEVICE_ID);
    let unknown_device = hex(&[0xAB; 16]);
    let timestamp = now_secs().to_string();
    let stale = now_secs().saturating_sub(1_000).to_string();
    let good_sig = hex(&sync_signature(&relay, now_secs()));
    let zero_sig = hex(&[0u8; 64]);

    // No headers at all.
    assert_sync_error(&app, 401, &[], "missing X-GFC-Device-Id header").await;
    // Device id is not hex, then not 16 bytes.
    assert_sync_error(&app, 400, &[("x-gfc-device-id", "zz")], "X-GFC-Device-Id must be hex").await;
    assert_sync_error(
        &app,
        400,
        &[("x-gfc-device-id", "abcd")],
        "X-GFC-Device-Id must be 16 bytes (32 hex chars)",
    )
    .await;
    // Timestamp missing, then unparsable.
    assert_sync_error(
        &app,
        401,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-signature", good_sig.as_str()),
        ],
        "missing X-GFC-Timestamp header",
    )
    .await;
    assert_sync_error(
        &app,
        400,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-timestamp", "soon"),
            ("x-gfc-signature", good_sig.as_str()),
        ],
        "X-GFC-Timestamp must be unix seconds",
    )
    .await;
    // Signature missing, then not hex.
    assert_sync_error(
        &app,
        401,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-timestamp", timestamp.as_str()),
        ],
        "missing X-GFC-Signature header",
    )
    .await;
    assert_sync_error(
        &app,
        400,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-timestamp", timestamp.as_str()),
            ("x-gfc-signature", "nothex"),
        ],
        "X-GFC-Signature must be hex",
    )
    .await;
    // Timestamp outside the allowed skew window.
    assert_sync_error(
        &app,
        401,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-timestamp", stale.as_str()),
            ("x-gfc-signature", good_sig.as_str()),
        ],
        "X-GFC-Timestamp is outside the allowed skew",
    )
    .await;
    // Activated device, but the signature does not verify.
    assert_sync_error(
        &app,
        401,
        &[
            ("x-gfc-device-id", device.as_str()),
            ("x-gfc-timestamp", timestamp.as_str()),
            ("x-gfc-signature", zero_sig.as_str()),
        ],
        "invalid device signature",
    )
    .await;
    // Well-formed request from a device that was never activated.
    assert_sync_error(
        &app,
        403,
        &[
            ("x-gfc-device-id", unknown_device.as_str()),
            ("x-gfc-timestamp", timestamp.as_str()),
            ("x-gfc-signature", good_sig.as_str()),
        ],
        "device is not activated",
    )
    .await;
}
