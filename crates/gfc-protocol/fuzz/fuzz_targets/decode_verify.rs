//! Fuzz target: `decode_verify` and every other parser in gfc-protocol must
//! never panic on arbitrary input (CLAUDE.md §6.1 "Test wajib").
//!
//! Input layout: K_id(16) ‖ K_enc(16) ‖ K_mac(16) ‖ epoch_u64_be(8) ‖ packet(13) ‖ rest.
#![no_main]

use gfc_protocol::{
    BeaconKeys, ObservationRecord, decode_verify, parse_ble_manufacturer_ad, parse_header,
};
use libfuzzer_sys::fuzz_target;

const HEADER: usize = 16 * 3 + 8 + 13;

fuzz_target!(|data: &[u8]| {
    // Parsers that take arbitrary-length input.
    let _ = ObservationRecord::parse(data);
    let _ = parse_ble_manufacturer_ad(data);

    let Some((head, _rest)) = data.split_first_chunk::<HEADER>() else {
        return;
    };
    let (k_id, tail) = head.split_first_chunk::<16>().unwrap_or((&[0; 16], &[]));
    let (k_enc, tail) = tail.split_first_chunk::<16>().unwrap_or((&[0; 16], &[]));
    let (k_mac, tail) = tail.split_first_chunk::<16>().unwrap_or((&[0; 16], &[]));
    let (epoch, tail) = tail.split_first_chunk::<8>().unwrap_or((&[0; 8], &[]));
    let Some(packet) = tail.first_chunk::<13>() else {
        return;
    };

    let keys = BeaconKeys::from_bytes(k_id, k_enc, k_mac);
    let epoch = u64::from_be_bytes(*epoch);
    let _ = parse_header(packet);
    let _ = decode_verify(&keys, epoch, packet);
    let _ = decode_verify(&keys, epoch.wrapping_add(1), packet);
});
