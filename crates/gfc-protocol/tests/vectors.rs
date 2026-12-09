//! Golden test vectors (CLAUDE.md §6.1). The same `vectors.json` is run by
//! the Kotlin tests through UniFFI and by the independent Python reference
//! (`just protocol-xcheck`); all three must agree byte for byte.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use gfc_protocol::{
    BeaconFields, BeaconKeys, decode_verify, derive_device_key, derive_trip_key, derive_trip_keys,
    encode, parse_header, pseudonym,
};
use serde::Deserialize;

const VECTORS: &str = include_str!("vectors.json");

#[derive(Deserialize)]
struct File {
    format: String,
    vectors: Vec<Vector>,
    negative: Vec<Negative>,
}

#[derive(Deserialize)]
struct Vector {
    name: String,
    device_master_key: String,
    device_id: String,
    trip_id: String,
    k_device: String,
    k_trip: String,
    k_id: String,
    k_enc: String,
    k_mac: String,
    epoch: String,
    fields: Fields,
    pid: String,
    packet: String,
}

#[derive(Deserialize)]
struct Fields {
    seg_no: u16,
    offset: u8,
    sos: bool,
    moving: bool,
    off_trail: bool,
    alert_ack: bool,
    battery_level: u8,
    minute: u8,
}

#[derive(Deserialize)]
struct Negative {
    name: String,
    k_id: String,
    k_enc: String,
    k_mac: String,
    epoch: String,
    packet: String,
    error: String,
}

fn unhex<const N: usize>(s: &str) -> [u8; N] {
    assert_eq!(s.len(), N * 2, "hex length of {s}");
    core::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
}

fn unhex_vec(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn load() -> File {
    let file: File = serde_json::from_str(VECTORS).unwrap();
    assert_eq!(file.format, "gfc-beacon-v1-test-vectors");
    file
}

#[test]
fn at_least_twenty_vectors() {
    let file = load();
    assert!(
        file.vectors.len() >= 20,
        "CLAUDE.md §6.1 requires >= 20 vectors"
    );
    assert!(!file.negative.is_empty());
}

#[test]
fn positive_vectors_match() {
    for v in load().vectors {
        let name = &v.name;
        let k_device = derive_device_key(&unhex(&v.device_master_key), &unhex_vec(&v.device_id));
        assert_eq!(*k_device, unhex::<16>(&v.k_device), "{name}: k_device");
        let k_trip = derive_trip_key(&k_device, &unhex_vec(&v.trip_id));
        assert_eq!(*k_trip, unhex::<32>(&v.k_trip), "{name}: k_trip");

        let keys = BeaconKeys::from_trip_key(&k_trip);
        assert_eq!(keys.k_id(), &unhex::<16>(&v.k_id), "{name}: k_id");
        assert_eq!(keys.k_enc(), &unhex::<16>(&v.k_enc), "{name}: k_enc");
        assert_eq!(keys.k_mac(), &unhex::<16>(&v.k_mac), "{name}: k_mac");
        let composed = derive_trip_keys(&k_device, &unhex_vec(&v.trip_id));
        assert_eq!(composed.k_mac(), keys.k_mac(), "{name}: derive_trip_keys");

        let fl = &v.fields;
        let fields = BeaconFields::new(fl.seg_no, fl.offset, fl.battery_level, fl.minute)
            .unwrap()
            .with_sos(fl.sos)
            .with_moving(fl.moving)
            .with_off_trail(fl.off_trail)
            .with_alert_ack(fl.alert_ack);
        let epoch: u64 = v.epoch.parse().unwrap();
        let packet = unhex::<13>(&v.packet);

        assert_eq!(encode(&keys, epoch, &fields), packet, "{name}: encode");
        let pid = u32::from_str_radix(&v.pid, 16).unwrap();
        assert_eq!(pseudonym(&keys, epoch), pid, "{name}: pseudonym");
        assert_eq!(parse_header(&packet).pid, pid, "{name}: header pid");
        assert_eq!(
            decode_verify(&keys, epoch, &packet),
            Ok(fields),
            "{name}: decode"
        );
    }
}

#[test]
fn negative_vectors_are_rejected_with_expected_code() {
    for n in load().negative {
        let keys = BeaconKeys::from_bytes(&unhex(&n.k_id), &unhex(&n.k_enc), &unhex(&n.k_mac));
        let epoch: u64 = n.epoch.parse().unwrap();
        let err = decode_verify(&keys, epoch, &unhex(&n.packet)).unwrap_err();
        assert_eq!(err.code(), n.error, "{}", n.name);
    }
}
