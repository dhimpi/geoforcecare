//! Resilience tests for offline bundle ingest (`POST /api/v1/gfc/bundles`).
//!
//! Covers the delay-tolerant networking path: large offline bundles, per-record
//! rejection without failing the batch, relay attribution, two-layer dedup,
//! Merkle custody receipts, transaction atomicity, and boundary rejections.
//!
//! Like `api.rs`, this needs `docker compose up -d db` and the dedicated test
//! database `gfc_web_test` (see `.env.testing`). Each scenario is a separate
//! `#[laravel::test]` with an isolated slot database rolled back on completion.

use std::time::{SystemTime, UNIX_EPOCH};

use gfc_ledger::ingest::{AcceptedObservation, compute_bundle_digest};
use gfc_ledger::receipt::{CustodyReceipt, build_inclusion_proof, verify_inclusion_proof};
use gfc_protocol::{BeaconFields, ObservationRecord, derive_trip_keys, encode, epoch_of};
use gfc_trust::cert::{DeviceCert, Ed25519Signer, P256TestSigner};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const TRIP_ID: [u8; 16] = [0xCC; 16];
const DEVICE_A: [u8; 16] = [0xD1; 16];
const DEVICE_C: [u8; 16] = [0xD3; 16];
const K_DEV: [u8; 16] = [0x77; 16];
const ADMIN_TOKEN: &str = "test-admin-token";
const RECEIPT_SEED_HEX: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const REGION_SEED_HEX: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const RELAY_LAT_E7: i32 = -81_077_000;
const RELAY_LON_E7: i32 = 1_129_220_000;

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

fn signer_from_hex(seed_hex: &str) -> Ed25519Signer {
    let seed: [u8; 32] = unhex(seed_hex).as_slice().try_into().expect("32-byte seed");
    Ed25519Signer::from_seed(seed).expect("valid seed")
}

async fn count(table: &str) -> i64 {
    let row = match table {
        "trips" => db::query!("SELECT COUNT(*) AS n FROM trips").scalar::<i64>().await,
        "presence_observations" => {
            db::query!("SELECT COUNT(*) AS n FROM presence_observations")
                .scalar::<i64>()
                .await
        }
        "custody_receipts" => {
            db::query!("SELECT COUNT(*) AS n FROM custody_receipts")
                .scalar::<i64>()
                .await
        }
        "rejected_observations" => {
            db::query!("SELECT COUNT(*) AS n FROM rejected_observations")
                .scalar::<i64>()
                .await
        }
        other => panic!("unknown table {other}"),
    };
    row.expect("count query").unwrap_or(0)
}

async fn register_trip(app: &Application, epoch_start: u64, epoch_end: u64) -> Value {
    let body = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_key": K_DEV.to_vec(),
        "epoch_start": epoch_start,
        "epoch_end": epoch_end,
        "mode": "LIVE",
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

async fn activate_device(app: &Application, device_id: [u8; 16], relay: &P256TestSigner) -> DeviceCert {
    let body = json!({
        "trip_id": TRIP_ID.to_vec(),
        "device_id": device_id.to_vec(),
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

/// Builds one 27-byte observation for `epoch`/`minute`, received at `rx_time`.
fn record_at(epoch: u64, minute: u8, rx_time: u64) -> [u8; 27] {
    let keys = derive_trip_keys(&K_DEV, &TRIP_ID);
    let fields = BeaconFields::new(12, 30, 6, minute)
        .expect("valid beacon fields")
        .with_moving(true);
    let beacon = encode(&keys, epoch, &fields);
    ObservationRecord {
        beacon,
        rx_time: u32::try_from(rx_time).expect("fits u32"),
        rx_lat_e7: RELAY_LAT_E7,
        rx_lon_e7: RELAY_LON_E7,
        rssi: -72,
        flags: 0,
    }
    .to_bytes()
}

/// Distinct `(epoch, minute)` slots for a bundle of `count` records, walking
/// backwards from the current epoch so the newest reading comes first.
fn slots(count: usize) -> Vec<(u64, u8, u64)> {
    let now = now_secs();
    let now_epoch = epoch_of(now);
    let mut out = Vec::with_capacity(count);
    let mut epoch = now_epoch;
    let mut minute = 14u8;
    while out.len() < count {
        // Clamp the reception time to "now" so a slot later in the current
        // epoch is not rejected for being in the future.
        let rx = (epoch * 900 + u64::from(minute) * 60 + 5).min(now);
        out.push((epoch, minute, rx));
        if minute == 0 {
            minute = 14;
            epoch -= 1;
        } else {
            minute -= 1;
        }
    }
    out
}

fn build_slots(count: usize) -> Vec<[u8; 27]> {
    slots(count)
        .into_iter()
        .map(|(epoch, minute, rx)| record_at(epoch, minute, rx))
        .collect()
}

fn flatten(records: &[[u8; 27]]) -> Vec<u8> {
    records.iter().flatten().copied().collect()
}

async fn post_bundle(
    app: &Application,
    cert: &DeviceCert,
    relay: &P256TestSigner,
    batch_seq: u64,
    raw: &[u8],
) -> (u16, Value) {
    let digest = compute_bundle_digest(&cert.device_id, batch_seq, raw);
    let signature = relay.sign(&digest).expect("sign bundle");
    let body = json!({
        "relay_cert_json": serde_json::to_string(cert).expect("serialize cert"),
        "batch_seq": batch_seq,
        "raw_records": raw.to_vec(),
        "relay_signature": signature,
    });
    let response = app.post("/api/v1/gfc/bundles").json(&body).await;
    let status = response.status().as_u16();
    (status, response.json())
}

fn receipt_from(value: &Value) -> CustodyReceipt {
    serde_json::from_value(value["receipt"].clone()).expect("CustodyReceipt json")
}

// Each scenario is its own `#[laravel::test]`; `refresh_database` isolates and
// rolls back its slot, so no manual cleanup is needed and tests may run in
// parallel.

#[laravel::test]
async fn large_offline_bundle_is_accepted(app: Application) {
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(40), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;

    // A ~500-record offline bundle is accepted; presence_current tracks the
    // newest beacon time, not bundle order.
    let records = build_slots(500);
    let raw = flatten(&records);
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["accepted_count"], json!(500), "{body}");
    assert_eq!(body["newly_inserted"], json!(500), "{body}");
    assert_eq!(body["idempotent_replays"], json!(0), "{body}");
    assert_eq!(body["rejected"], json!([]), "{body}");
    assert_eq!(count("presence_observations").await, 500);

    // Newest slot = current epoch, minute 14.
    let newest = now_epoch * 900 + 14 * 60;
    let last_seen = db::query!("SELECT last_seen FROM presence_current")
        .scalar::<i64>()
        .await
        .expect("presence query")
        .expect("presence row");
    assert_eq!(
        u64::try_from(last_seen).expect("non-negative"),
        newest,
        "presence_current keeps the newest beacon time, not the last record in the bundle"
    );
}

#[laravel::test]
async fn bad_records_are_rejected_per_record(app: Application) {
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(40), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;

    let good = build_slots(3);
    let mut corrupted = record_at(now_epoch.saturating_sub(5), 10, (now_epoch - 5) * 900 + 605);
    corrupted[12] ^= 0xFF; // flip the last byte of the beacon's 40-bit MAC
    let mut future = record_at(now_epoch.saturating_sub(6), 11, (now_epoch - 6) * 900 + 665);
    // Move the reception time past the allowed future skew.
    let future_rx = u32::try_from(now_secs() + 3_600).expect("fits u32");
    future[13..17].copy_from_slice(&future_rx.to_be_bytes());

    let mut raw = flatten(&good);
    raw.extend_from_slice(&corrupted);
    raw.extend_from_slice(&future);
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["accepted_count"], json!(3), "{body}");
    assert_eq!(body["newly_inserted"], json!(3), "{body}");
    let reasons: Vec<&str> = body["rejected"]
        .as_array()
        .expect("rejected array")
        .iter()
        .map(|item| item["reason"].as_str().expect("reason"))
        .collect();
    assert_eq!(reasons, vec!["bad_mac", "out_of_window"], "{body}");
    assert_eq!(count("presence_observations").await, 3);
    assert_eq!(count("rejected_observations").await, 2);

    // A relay re-uploads until it holds a receipt: the same bundle again must not
    // count its rejections twice on the Audit page.
    let (status, again) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(count("rejected_observations").await, 2);
}

#[laravel::test]
async fn relay_attribution_binds_observation_id(app: Application) {
    // A relay carrying another trip's beacons is accepted; the relay id is
    // recorded, and the same beacon via a second relay yields a different
    // observation id.
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let relay_c = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;
    let cert_c = activate_device(&app, DEVICE_C, &relay_c).await;

    let records = build_slots(1);
    let raw = flatten(&records);
    let (status, via_a) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{via_a}");
    let (status, via_c) = post_bundle(&app, &cert_c, &relay_c, 1, &raw).await;
    assert_eq!(status, 200, "{via_c}");
    assert_eq!(via_a["accepted_count"], json!(1), "{via_a}");
    assert_eq!(via_c["accepted_count"], json!(1), "{via_c}");

    let record = ObservationRecord::parse(&records[0]).expect("parse record");
    let id_via_a = record.observation_id(&DEVICE_A);
    let id_via_c = record.observation_id(&DEVICE_C);
    assert_ne!(id_via_a, id_via_c, "observation id binds the relay device");
    #[derive(db::FromRow)]
    struct RelayRow {
        relay_device_id: Vec<u8>,
    }
    let stored_relays: Vec<Vec<u8>> =
        db::query!("SELECT relay_device_id FROM presence_observations ORDER BY relay_device_id")
            .select_as::<RelayRow>()
            .await
            .expect("relay query")
            .into_iter()
            .map(|row| row.relay_device_id)
            .collect();
    assert_eq!(stored_relays.len(), 2, "both relays persisted their observation");
    assert!(stored_relays.contains(&DEVICE_A.to_vec()), "{stored_relays:?}");
    assert!(stored_relays.contains(&DEVICE_C.to_vec()), "{stored_relays:?}");
    assert_eq!(count("presence_observations").await, 2);
}

#[laravel::test]
async fn duplicate_bundles_are_idempotent(app: Application) {
    // Dedup: identical bundle is idempotent, an in-bundle duplicate raw packet
    // is skipped, and a re-upload after a "restart" still inserts nothing.
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;

    let records = build_slots(2);
    let raw = flatten(&records);
    let (_, first) = post_bundle(&app, &cert_a, &relay_a, 7, &raw).await;
    let (_, second) = post_bundle(&app, &cert_a, &relay_a, 7, &raw).await;
    assert_eq!(first["newly_inserted"], json!(2), "{first}");
    assert_eq!(second["newly_inserted"], json!(0), "{second}");
    assert_eq!(second["idempotent_replays"], json!(2), "{second}");
    assert_eq!(
        receipt_from(&first).merkle_root,
        receipt_from(&second).merkle_root,
        "idempotent re-upload yields the same Merkle root"
    );
    assert_eq!(count("presence_observations").await, 2);

    // The very same bytes listed twice inside one bundle insert once.
    let mut duplicated = raw.clone();
    duplicated.extend_from_slice(&raw[..27]);
    let (_, dup_in_bundle) = post_bundle(&app, &cert_a, &relay_a, 8, &duplicated).await;
    assert_eq!(dup_in_bundle["accepted_count"], json!(2), "{dup_in_bundle}");
    assert_eq!(dup_in_bundle["newly_inserted"], json!(0), "{dup_in_bundle}");
    assert_eq!(count("presence_observations").await, 2);

    // A fresh request (simulating a server restart) cannot re-insert either.
    let (_, after_restart) = post_bundle(&app, &cert_a, &relay_a, 7, &raw).await;
    assert_eq!(after_restart["newly_inserted"], json!(0), "{after_restart}");
    assert_eq!(count("presence_observations").await, 2);
}

#[laravel::test]
async fn custody_receipt_covers_accepted_ids_and_persists(app: Application) {
    // Custody receipt + Merkle proofs cover exactly the accepted ids, and the
    // receipt is persisted matching the response.
    let now_epoch = epoch_of(now_secs());
    let receipt_signer = signer_from_hex(RECEIPT_SEED_HEX);
    let receipt_pub = receipt_signer.public_key();
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;

    let records = build_slots(5);
    let raw = flatten(&records);
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["rejected"], json!([]), "{body}");

    let accepted_ids: Vec<[u8; 16]> = records
        .iter()
        .map(|record| {
            ObservationRecord::parse(record)
                .expect("parse record")
                .observation_id(&DEVICE_A)
        })
        .collect();
    let receipt = receipt_from(&body);
    let digest = compute_bundle_digest(&DEVICE_A, 1, &raw);
    receipt
        .verify_for_ids(&receipt_pub, &digest, &accepted_ids)
        .expect("receipt signs and matches the accepted ids");
    assert_eq!(receipt.accepted_count, 5);
    assert_eq!(receipt.rejected_count, 0);

    for (index, id) in accepted_ids.iter().enumerate() {
        let proof = build_inclusion_proof(&accepted_ids, index).expect("build proof");
        verify_inclusion_proof(id, &proof, &receipt.merkle_root).expect("each accepted id is in the Merkle root");
    }
    let mut tampered = accepted_ids[0];
    tampered[0] ^= 0xFF;
    let proof = build_inclusion_proof(&accepted_ids, 0).expect("build proof");
    assert!(
        verify_inclusion_proof(&tampered, &proof, &receipt.merkle_root).is_err(),
        "a tampered id must fail the inclusion proof"
    );

    // The receipt is also persisted and matches what the response returned.
    #[derive(db::FromRow)]
    struct ReceiptRow {
        bundle_digest: Vec<u8>,
        relay_device_id: Vec<u8>,
        merkle_root: Vec<u8>,
        signature: Vec<u8>,
        accepted_count: i32,
        batch_seq: i64,
    }
    let stored = db::query!(
        "SELECT bundle_digest, relay_device_id, merkle_root, signature, accepted_count, batch_seq \
         FROM custody_receipts"
    )
    .select_one_as::<ReceiptRow>()
    .await
    .expect("receipt query")
    .expect("a receipt row after a successful ingest");
    assert_eq!(stored.bundle_digest, digest.to_vec(), "bundle digest persisted");
    assert_eq!(stored.relay_device_id, DEVICE_A.to_vec(), "relay id persisted");
    assert_eq!(
        stored.merkle_root,
        receipt.merkle_root.to_vec(),
        "Merkle root persisted"
    );
    assert_eq!(stored.signature, receipt.signature, "receipt signature persisted");
    assert_eq!(stored.accepted_count, 5, "accepted count persisted");
    assert_eq!(stored.batch_seq, 1, "batch sequence persisted");
}

#[laravel::test]
async fn failed_persist_rolls_back_atomically(app: Application) {
    // Atomicity: a failure after persisting rolls back observations and
    // receipts together.
    let now_epoch = epoch_of(now_secs());
    let receipt_signer = signer_from_hex(RECEIPT_SEED_HEX);
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;

    let observation_id = [0xAB; 16];
    let observation = AcceptedObservation {
        observation_id,
        beacon_id: [0xAC; 16],
        raw_record: record_at(now_epoch, 1, now_epoch * 900 + 65),
        status_bits: 0,
        trip_id: TRIP_ID,
        relay_device_id: DEVICE_A,
        epoch: now_epoch,
        minute: 1,
        beacon_unix_secs: now_epoch * 900 + 60,
        rx_time: u32::try_from(now_epoch * 900 + 65).expect("fits u32"),
        rx_lat_e7: RELAY_LAT_E7,
        rx_lon_e7: RELAY_LON_E7,
        rssi: -70,
        seg_no: 12,
        offset: 30,
        sos: false,
        moving: true,
        off_trail: false,
        alert_ack: false,
        battery_level: 6,
    };
    let receipt = CustodyReceipt::issue(
        &receipt_signer,
        DEVICE_A,
        compute_bundle_digest(&DEVICE_A, 1, &[]),
        &[observation_id],
        0,
        now_secs(),
    )
    .expect("issue receipt");

    {
        use app::repositories::observations;
        use gfc_exposure::OperationalMode;
        let rollback = app
            .scope(async || {
                db::transaction(async |_tx| {
                    observations::persist_bundle(OperationalMode::Live, &[observation], &[], &receipt, 1).await?;
                    Err::<u64, laravel::Error>(laravel::Error::msg("forced mid-ingest failure"))
                })
                .await
            })
            .await;
        assert!(rollback.is_err(), "transaction reports the forced failure");
    }
    assert_eq!(count("presence_observations").await, 0, "no partial observations");
    assert_eq!(count("custody_receipts").await, 0, "no partial receipt");
}

#[laravel::test]
async fn boundary_rejections_return_status_and_persist_nothing(app: Application) {
    // Boundary rejections (bad signature, bad length, empty, expired cert,
    // revoked relay, unknown device) and the body limit return the right status
    // and persist nothing.
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;
    let raw = flatten(&build_slots(1));

    // Wrong P-256 signature.
    let wrong = P256TestSigner::generate().expect("p256 key");
    let digest = compute_bundle_digest(&DEVICE_A, 1, &raw);
    let forged_signature = wrong.sign(&digest).expect("sign");
    let body = json!({
        "relay_cert_json": serde_json::to_string(&cert_a).expect("serialize"),
        "batch_seq": 1,
        "raw_records": raw,
        "relay_signature": forged_signature,
    });
    app.post("/api/v1/gfc/bundles").json(body).await.assert_status(403);

    // Record payload length not a multiple of 27.
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 2, &raw[..26]).await;
    assert_eq!(status, 400, "{body}");

    // Empty bundle.
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 3, &[]).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(count("presence_observations").await, 0, "rejections persist nothing");

    // Expired device certificate stored for the relay.
    let region_signer = signer_from_hex(REGION_SEED_HEX);
    let expired = DeviceCert::issue(
        &region_signer,
        DEVICE_A,
        "tn-semeru",
        relay_a.public_key_bytes(),
        0,
        1, // long expired
    )
    .expect("issue expired cert");
    let expired_json = db::Json(serde_json::to_value(&expired).expect("serialize expired cert"));
    db::query!("UPDATE devices SET cert_json = {expired_json} WHERE id = {DEVICE_A}")
        .statement()
        .await
        .expect("store expired cert");
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 4, &raw).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(count("presence_observations").await, 0);

    // Revoked relay is refused even with a fresh signature.
    app.post("/api/v1/gfc/revocations/publish")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({ "revoked_device_ids": [hex(&DEVICE_A)], "revoked_trip_ids": [] }))
        .await
        .assert_status(200);
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 5, &raw).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(count("presence_observations").await, 0);

    // Unknown device is refused before any ingest work.
    let unregistered = DeviceCert::issue(
        &region_signer,
        [0xEE; 16],
        "tn-semeru",
        wrong.public_key_bytes(),
        now_secs(),
        now_secs() + 3_600,
    )
    .expect("issue cert");
    let (status, body) = post_bundle(&app, &unregistered, &wrong, 6, &raw).await;
    assert_eq!(status, 403, "{body}");

    // Oversized bundles are refused by the body limit (413).
    let oversized = vec![0u8; 300_000];
    let (status, _) = post_bundle(&app, &cert_a, &relay_a, 7, &oversized).await;
    assert_eq!(status, 413, "bundles over the 256 KB limit are rejected");
}

#[laravel::test]
async fn revoked_trip_is_rejected_per_record(app: Application) {
    // A revoked trip is rejected per record; nothing is persisted.
    let now_epoch = epoch_of(now_secs());
    register_trip(&app, now_epoch.saturating_sub(4), now_epoch).await;
    let relay_a = P256TestSigner::generate().expect("p256 key");
    let cert_a = activate_device(&app, DEVICE_A, &relay_a).await;

    app.post("/api/v1/gfc/revocations/publish")
        .header("authorization", format!("Bearer {ADMIN_TOKEN}"))
        .json(json!({
            "revoked_device_ids": [],
            "revoked_trip_ids": [hex(&TRIP_ID)],
        }))
        .await
        .assert_status(200);

    let raw = flatten(&build_slots(2));
    let (status, body) = post_bundle(&app, &cert_a, &relay_a, 1, &raw).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["accepted_count"], json!(0), "{body}");
    assert_eq!(body["newly_inserted"], json!(0), "{body}");
    let reasons: Vec<&str> = body["rejected"]
        .as_array()
        .expect("rejected array")
        .iter()
        .map(|item| item["reason"].as_str().expect("reason"))
        .collect();
    assert_eq!(reasons, vec!["revoked", "revoked"], "{body}");
    assert_eq!(
        count("presence_observations").await,
        0,
        "a revoked trip persists nothing"
    );
}
