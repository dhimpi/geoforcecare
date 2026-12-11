#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use gfc_ffi::{
    BeaconFieldsRecord, ObservationRecordFfi, TripBeaconKeys, TrustStore,
    build_ble_manufacturer_ad, bundle_signing_payload, decode_observation, derive_trip_key,
    encode_observation, observation_id, parse_ble_manufacturer_ad, reassemble_ews_payload,
    split_ews_payload, verify_device_chain, verify_relay_bundle_signature, verify_signed_alert,
};
use gfc_trust::alert::{AlertMode, SignedAlert, UnsignedAlert};
use gfc_trust::cert::{DeviceCert, Ed25519Signer, P256TestSigner, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use serde_json::json;

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

#[test]
fn generate_and_verify_cross_language_ffi_vectors() {
    let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
    let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();
    let region_cert = RegionKeyCert::issue(
        &root,
        "tn-semeru",
        region.public_key(),
        1_000,
        9_000_000_000,
    )
    .unwrap();

    let relay_p256 = P256TestSigner::generate().unwrap();
    let relay_id = [0xD1; 16];
    let device_cert = DeviceCert::issue(
        &region,
        relay_id,
        "tn-semeru",
        relay_p256.public_key_bytes(),
        1_000,
        9_000_000_000,
    )
    .unwrap();
    let rev_list =
        RevocationList::issue(&root, 1, 1_500, BTreeSet::new(), BTreeSet::new()).unwrap();

    // 1. Beacon & BLE Manufacturer AD
    let k_device = [0x42u8; 16];
    let trip_id = [0x99u8; 16];
    let k_trip = derive_trip_key(k_device.to_vec(), trip_id.to_vec()).unwrap();
    let keys = TripBeaconKeys::from_trip_key(k_trip.clone()).unwrap();
    let fields = BeaconFieldsRecord {
        seg_no: 4,
        offset: 18,
        sos: false,
        moving: true,
        off_trail: false,
        alert_ack: true,
        battery_level: 6,
        minute: 5,
    };
    let epoch = 1_996_512u64;
    let beacon = keys.encode(epoch, fields).unwrap();
    let ble_ad = build_ble_manufacturer_ad(beacon.clone()).unwrap();
    assert_eq!(parse_ble_manufacturer_ad(ble_ad.clone()).unwrap(), beacon);

    // 2. ObservationRecord 27 byte & Observation ID
    let obs = ObservationRecordFfi {
        beacon: beacon.clone(),
        rx_time: 1_796_861_100,
        rx_lat_e7: -81_077_000,
        rx_lon_e7: 1_129_220_000,
        rssi: -64,
        flags: 0,
    };
    let obs_bytes = encode_observation(obs.clone()).unwrap();
    let obs_id = observation_id(beacon.clone(), relay_id.to_vec(), obs.rx_time).unwrap();
    assert_eq!(decode_observation(obs_bytes.clone()).unwrap(), obs);

    // 3. Relay Bundle Digest & DER Signature
    let batch_seq = 1u64;
    let bundle_digest =
        bundle_signing_payload(relay_id.to_vec(), batch_seq, obs_bytes.clone()).unwrap();
    let der_sig = relay_p256.sign(&bundle_digest).unwrap();
    let device_cert_json = serde_json::to_string(&device_cert).unwrap();
    assert_eq!(
        verify_relay_bundle_signature(
            device_cert_json.clone(),
            batch_seq,
            obs_bytes.clone(),
            der_sig.clone()
        )
        .unwrap(),
        bundle_digest
    );

    // 4. SignedAlert (LIVE) & EWS 7x11 Fragments
    let rec_text = "Masyarakat dan pendaki dilarang memasuki radius 3 km dari kawah aktif.";
    let alert = SignedAlert::sign(
        &region,
        UnsignedAlert {
            alert_id: "alert-vec-001".to_owned(),
            mode: AlertMode::Live,
            source: "MAGMA Indonesia, PVMBG".to_owned(),
            volcano_code: "SMR".to_owned(),
            level_text: "Level III (Siaga)".to_owned(),
            recommendation_text: rec_text.to_owned(),
            magma_published_at: 1_796_860_000,
            gfc_fetched_at: 1_796_860_005,
            gfc_signed_at: 1_796_860_010,
            ttl_secs: 900,
            zone_ref: "semeru-3km".to_owned(),
        },
    )
    .unwrap();
    let alert_json = serde_json::to_string(&alert).unwrap();
    let verdict = verify_signed_alert(
        region.public_key().to_vec(),
        alert_json.clone(),
        1_796_860_200,
        "LIVE".to_owned(),
        15,
    )
    .unwrap();
    assert_eq!(verdict.recommendation_text, rec_text);

    let ews_payload: Vec<u8> = (0u8..77).collect();
    let ews_fragments = split_ews_payload(ews_payload.clone()).unwrap();
    assert_eq!(
        reassemble_ews_payload(ews_fragments.clone()).unwrap(),
        ews_payload
    );

    let store = TrustStore::new(root.public_key().to_vec()).unwrap();
    let rev_json = serde_json::to_string(&rev_list).unwrap();
    let region_cert_json = serde_json::to_string(&region_cert).unwrap();
    assert_eq!(
        store.apply_revocation_list_json(rev_json.clone()).unwrap(),
        1
    );
    assert_eq!(
        verify_device_chain(
            &store,
            region_cert_json.clone(),
            device_cert_json.clone(),
            2_000
        )
        .unwrap(),
        relay_id
    );

    let vector_doc = json!({
        "schema_version": 1,
        "trust": {
            "root_public_key_hex": to_hex(&root.public_key()),
            "region_public_key_hex": to_hex(&region.public_key()),
            "region_cert_json": region_cert_json,
            "device_cert_json": device_cert_json,
            "revocation_list_json": rev_json,
            "relay_device_id_hex": to_hex(&relay_id),
            "cert_verify_now_unix": 2_000u64,
        },
        "beacon": {
            "k_device_hex": to_hex(&k_device),
            "trip_id_hex": to_hex(&trip_id),
            "k_trip_hex": to_hex(&k_trip),
            "epoch": epoch,
            "beacon_hex": to_hex(&beacon),
            "ble_ad_hex": to_hex(&ble_ad),
        },
        "observation": {
            "rx_time": obs.rx_time,
            "rx_lat_e7": obs.rx_lat_e7,
            "rx_lon_e7": obs.rx_lon_e7,
            "rssi": obs.rssi,
            "flags": obs.flags,
            "observation_hex": to_hex(&obs_bytes),
            "observation_id_hex": to_hex(&obs_id),
        },
        "bundle": {
            "batch_seq": batch_seq,
            "bundle_digest_hex": to_hex(&bundle_digest),
            "der_signature_hex": to_hex(&der_sig),
        },
        "alert": {
            "signed_alert_json": alert_json,
            "verify_now_unix": 1_796_860_200u64,
            "expected_mode": "LIVE",
            "max_clock_skew_secs": 15u64,
            "expected_recommendation_text": rec_text,
        },
        "ews": {
            "payload_hex": to_hex(&ews_payload),
            "fragments_hex": ews_fragments.iter().map(|f| to_hex(f)).collect::<Vec<_>>(),
        }
    });

    let out_path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/vectors/ffi_cross_lang_v1.json"
    );
    let serialized = serde_json::to_string_pretty(&vector_doc).unwrap() + "\n";
    if let Ok(existing) = std::fs::read_to_string(out_path) {
        let parsed: serde_json::Value = serde_json::from_str(&existing).unwrap();
        assert_eq!(
            from_hex(parsed["beacon"]["beacon_hex"].as_str().unwrap()),
            beacon
        );
    }
    std::fs::write(out_path, serialized).unwrap();
}
