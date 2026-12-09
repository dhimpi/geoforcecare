//! Generates the golden test vectors `tests/vectors.json` (CLAUDE.md §6.1).
//!
//! ```text
//! cargo run -p gfc-protocol --example gen_vectors > crates/gfc-protocol/tests/vectors.json
//! ```
//!
//! Only regenerate on a deliberate protocol change: the same file is checked
//! by `tests/vectors.rs`, by the Kotlin tests on Android (via UniFFI) and by
//! the independent Python reference (`just protocol-xcheck`).
//!
//! All keys are deterministic TEST keys derived from public labels — they are
//! not secrets and must never be used outside tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use gfc_protocol::{
    BeaconFields, BeaconKeys, ProtocolError, decode_verify, derive_device_key, derive_trip_key,
    encode, epoch_of, pseudonym,
};
use serde_json::json;
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Deterministic test bytes: `SHA-256("GFC/v1/test-vector/" ‖ label)[..N]`.
fn label_bytes<const N: usize>(label: &str) -> [u8; N] {
    let digest = Sha256::digest(format!("GFC/v1/test-vector/{label}").as_bytes());
    let mut out = [0u8; N];
    out.copy_from_slice(&digest[..N]);
    out
}

struct Case {
    name: &'static str,
    master: [u8; 32],
    device_id: [u8; 16],
    trip_id: [u8; 16],
    epoch: u64,
    fields: BeaconFields,
}

fn f(seg: u16, off: u8, bat: u8, min: u8, flags: [bool; 4]) -> BeaconFields {
    BeaconFields::new(seg, off, bat, min)
        .unwrap()
        .with_sos(flags[0])
        .with_moving(flags[1])
        .with_off_trail(flags[2])
        .with_alert_ack(flags[3])
}

const NONE: [bool; 4] = [false; 4];
const ALL: [bool; 4] = [true; 4];

fn cases() -> Vec<Case> {
    let seq32: [u8; 32] = core::array::from_fn(|i| i as u8);
    let dev_a: [u8; 16] = label_bytes("device-a");
    let dev_b: [u8; 16] = label_bytes("device-b");
    let trip_1: [u8; 16] = label_bytes("trip-1");
    let trip_2: [u8; 16] = label_bytes("trip-2");
    let master_x: [u8; 32] = label_bytes("master-x");
    // 2023-12-03T07:54:00Z and 2026-12-10T00:00:00Z as epochs.
    let e_2023 = epoch_of(1_701_590_040);
    let e_2026 = epoch_of(1_796_860_800);

    let mut v = vec![
        Case {
            name: "zero_master_epoch0_min_fields",
            master: [0; 32],
            device_id: [0; 16],
            trip_id: [0; 16],
            epoch: 0,
            fields: f(0, 0, 0, 0, NONE),
        },
        Case {
            name: "zero_master_epoch0_max_fields",
            master: [0; 32],
            device_id: [0; 16],
            trip_id: [0; 16],
            epoch: 0,
            fields: f(1023, 63, 7, 14, ALL),
        },
        Case {
            name: "seq_master_epoch1",
            master: seq32,
            device_id: dev_a,
            trip_id: trip_1,
            epoch: 1,
            fields: f(1, 1, 1, 1, NONE),
        },
        Case {
            name: "seq_master_epoch7_lo3_all_ones",
            master: seq32,
            device_id: dev_a,
            trip_id: trip_1,
            epoch: 7,
            fields: f(512, 32, 4, 7, NONE),
        },
        Case {
            name: "seq_master_epoch8_lo3_wraps",
            master: seq32,
            device_id: dev_a,
            trip_id: trip_1,
            epoch: 8,
            fields: f(512, 32, 4, 7, NONE),
        },
        Case {
            name: "seq_master_epoch9",
            master: seq32,
            device_id: dev_a,
            trip_id: trip_1,
            epoch: 9,
            fields: f(513, 33, 4, 8, [false, true, false, false]),
        },
        Case {
            name: "ff_master_epoch255",
            master: [0xff; 32],
            device_id: [0xff; 16],
            trip_id: [0xff; 16],
            epoch: 255,
            fields: f(1023, 0, 0, 14, NONE),
        },
        Case {
            name: "sos_only",
            master: master_x,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: e_2026,
            fields: f(300, 10, 2, 3, [true, false, false, false]),
        },
        Case {
            name: "moving_only",
            master: master_x,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: e_2026,
            fields: f(300, 11, 2, 4, [false, true, false, false]),
        },
        Case {
            name: "off_trail_only",
            master: master_x,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: e_2026,
            fields: f(301, 0, 2, 5, [false, false, true, false]),
        },
        Case {
            name: "alert_ack_only",
            master: master_x,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: e_2026,
            fields: f(302, 63, 2, 6, [false, false, false, true]),
        },
        Case {
            name: "same_trip_next_epoch_new_pid",
            master: master_x,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: e_2026 + 1,
            fields: f(302, 63, 2, 6, [false, false, false, true]),
        },
        Case {
            name: "epoch_2023_12_03_0754z",
            master: master_x,
            device_id: dev_a,
            trip_id: trip_1,
            epoch: e_2023,
            fields: f(87, 40, 5, 12, [false, true, false, false]),
        },
        Case {
            name: "u32_max_epoch",
            master: seq32,
            device_id: dev_b,
            trip_id: trip_1,
            epoch: u64::from(u32::MAX),
            fields: f(640, 20, 3, 0, NONE),
        },
        Case {
            name: "epoch_2_pow_40",
            master: seq32,
            device_id: dev_b,
            trip_id: trip_2,
            epoch: 1 << 40,
            fields: f(1000, 50, 6, 13, [true, true, false, false]),
        },
        Case {
            name: "epoch_u64_max_minus_1",
            master: [0xa5; 32],
            device_id: dev_a,
            trip_id: trip_2,
            epoch: u64::MAX - 1,
            fields: f(4, 4, 4, 4, [false, false, true, true]),
        },
        Case {
            name: "epoch_u64_max",
            master: [0xa5; 32],
            device_id: dev_a,
            trip_id: trip_2,
            epoch: u64::MAX,
            fields: f(1023, 63, 7, 14, ALL),
        },
    ];
    // Battery levels 0..=7 on one trip, consecutive minutes of one epoch.
    for level in 0..=7u8 {
        v.push(Case {
            name: [
                "battery_level_0",
                "battery_level_1",
                "battery_level_2",
                "battery_level_3",
                "battery_level_4",
                "battery_level_5",
                "battery_level_6",
                "battery_level_7",
            ][usize::from(level)],
            master: master_x,
            device_id: dev_a,
            trip_id: trip_2,
            epoch: e_2026 + 4,
            fields: f(u16::from(level) * 128, level * 9, level, level * 2, NONE),
        });
    }
    v
}

fn main() {
    let mut vectors = Vec::new();
    let mut packets = Vec::new();
    for c in cases() {
        let k_device = derive_device_key(&c.master, &c.device_id);
        let k_trip = derive_trip_key(&k_device, &c.trip_id);
        let keys = BeaconKeys::from_trip_key(&k_trip);
        let pkt = encode(&keys, c.epoch, &c.fields);
        assert_eq!(decode_verify(&keys, c.epoch, &pkt), Ok(c.fields));
        let fl = c.fields;
        let entry = json!({
            "name": c.name,
            "device_master_key": hex(&c.master),
            "device_id": hex(&c.device_id),
            "trip_id": hex(&c.trip_id),
            "k_device": hex(k_device.as_ref()),
            "k_trip": hex(k_trip.as_ref()),
            "k_id": hex(keys.k_id()),
            "k_enc": hex(keys.k_enc()),
            "k_mac": hex(keys.k_mac()),
            "epoch": c.epoch.to_string(),
            "fields": {
                "seg_no": fl.seg_no(), "offset": fl.offset(),
                "sos": fl.sos(), "moving": fl.moving(), "off_trail": fl.off_trail(), "alert_ack": fl.alert_ack(),
                "battery_level": fl.battery_level(), "minute": fl.minute(),
            },
            "pid": format!("{:08x}", pseudonym(&keys, c.epoch)),
            "packet": hex(&pkt),
        });
        packets.push((c.name, keys, c.epoch, pkt));
        vectors.push(entry);
    }

    // Negative vectors: must be rejected with the given error code.
    let mut negative = Vec::new();
    let mut push_neg = |name: &str, keys: &BeaconKeys, epoch: u64, pkt: [u8; 13], why: &str| {
        let err: ProtocolError = decode_verify(keys, epoch, &pkt).expect_err(name);
        negative.push(json!({
            "name": name,
            "description": why,
            "k_id": hex(keys.k_id()),
            "k_enc": hex(keys.k_enc()),
            "k_mac": hex(keys.k_mac()),
            "epoch": epoch.to_string(),
            "packet": hex(&pkt),
            "error": err.code(),
        }));
    };
    let (_, keys, epoch, pkt) = &packets[12]; // epoch_2023_12_03_0754z
    let mut flipped_mac = *pkt;
    flipped_mac[12] ^= 0x01;
    push_neg(
        "mac_last_bit_flipped",
        keys,
        *epoch,
        flipped_mac,
        "flip the last MAC bit",
    );
    let mut flipped_ct = *pkt;
    flipped_ct[5] ^= 0x10;
    push_neg(
        "ciphertext_bit_flipped",
        keys,
        *epoch,
        flipped_ct,
        "flip one ciphertext bit",
    );
    push_neg(
        "replay_next_epoch",
        keys,
        epoch + 1,
        *pkt,
        "valid packet verified one epoch later",
    );
    push_neg(
        "replay_epoch_plus_8",
        keys,
        epoch + 8,
        *pkt,
        "valid packet verified 8 epochs later (same low 3 bits)",
    );
    let mut forged = *pkt;
    // Replace pid with the real pseudonym of epoch+8 (bits 101..70 of the 104-bit value).
    let pid8 = pseudonym(keys, epoch + 8);
    let mut wide = [0u8; 16];
    wide[..13].copy_from_slice(&forged);
    let mut value = u128::from_be_bytes(wide) >> 24;
    value = (value & !(u128::from(u32::MAX) << 70)) | (u128::from(pid8) << 70);
    forged.copy_from_slice(&(value << 24).to_be_bytes()[..13]);
    push_neg(
        "pid_swapped_to_epoch_plus_8",
        keys,
        epoch + 8,
        forged,
        "correct pid for epoch+8 but MAC binds the original epoch",
    );
    let mut v00 = *pkt;
    v00[0] &= 0x3f;
    push_neg("version_00", keys, *epoch, v00, "version bits set to 00");
    let (_, other_keys, _, _) = &packets[7]; // sos_only (another trip)
    push_neg(
        "wrong_trip_keys",
        other_keys,
        *epoch,
        *pkt,
        "packet verified with another trip's keys",
    );

    let doc = json!({
        "format": "gfc-beacon-v1-test-vectors",
        "spec": "docs/PROTOCOL.md (CLAUDE.md §6.1)",
        "note": "TEST KEYS ONLY - deterministic, public, not secrets. Hex is lowercase; epoch is a decimal string (u64).",
        "id_encoding": "device_id and trip_id are passed to HKDF as raw bytes (16-byte UUID in production).",
        "vectors": vectors,
        "negative": negative,
    });
    println!("{}", serde_json::to_string_pretty(&doc).unwrap());
}
