//! Property tests (CLAUDE.md §6.1 "Test wajib"):
//! round-trip over the whole field space, any single bit flip is rejected,
//! replay in another epoch is rejected, random input never panics.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use gfc_protocol::{
    BeaconFields, BeaconKeys, ObservationRecord, PACKET_LEN, ProtocolError, decode_verify, encode,
    parse_header, pseudonym,
};
use proptest::prelude::*;

fn any_keys() -> impl Strategy<Value = BeaconKeys> {
    any::<([u8; 16], [u8; 16], [u8; 16])>()
        .prop_map(|(id, enc, mac)| BeaconKeys::from_bytes(&id, &enc, &mac))
}

fn any_fields() -> impl Strategy<Value = BeaconFields> {
    (
        0u16..=1023,
        0u8..=63,
        0u8..=7,
        0u8..=14,
        any::<(bool, bool, bool, bool)>(),
    )
        .prop_map(|(seg, off, bat, min, (sos, mov, off_trail, ack))| {
            BeaconFields::new(seg, off, bat, min)
                .unwrap()
                .with_sos(sos)
                .with_moving(mov)
                .with_off_trail(off_trail)
                .with_alert_ack(ack)
        })
}

proptest! {
    #[test]
    fn roundtrip(keys in any_keys(), epoch in any::<u64>(), fields in any_fields()) {
        let pkt = encode(&keys, epoch, &fields);
        prop_assert_eq!(decode_verify(&keys, epoch, &pkt), Ok(fields));
        let header = parse_header(&pkt);
        prop_assert_eq!(header.version, 1);
        prop_assert_eq!(header.pid, pseudonym(&keys, epoch));
    }

    #[test]
    fn any_single_bit_flip_is_rejected(
        keys in any_keys(), epoch in any::<u64>(), fields in any_fields(), bit in 0usize..PACKET_LEN * 8,
    ) {
        let mut pkt = encode(&keys, epoch, &fields);
        pkt[bit / 8] ^= 0x80 >> (bit % 8);
        prop_assert!(decode_verify(&keys, epoch, &pkt).is_err());
    }

    #[test]
    fn mac_or_ciphertext_bit_flip_fails_mac(
        keys in any_keys(), epoch in any::<u64>(), fields in any_fields(), bit in 34usize..PACKET_LEN * 8,
    ) {
        let mut pkt = encode(&keys, epoch, &fields);
        pkt[bit / 8] ^= 0x80 >> (bit % 8);
        prop_assert_eq!(decode_verify(&keys, epoch, &pkt), Err(ProtocolError::BadMac));
    }

    #[test]
    fn replay_in_another_epoch_is_rejected(
        keys in any_keys(), epoch in any::<u64>(), other in any::<u64>(), fields in any_fields(),
    ) {
        prop_assume!(epoch != other);
        let pkt = encode(&keys, epoch, &fields);
        prop_assert!(decode_verify(&keys, other, &pkt).is_err());
    }

    #[test]
    fn other_trip_keys_are_rejected(
        keys in any_keys(), other in any_keys(), epoch in any::<u64>(), fields in any_fields(),
    ) {
        prop_assume!(keys.k_id() != other.k_id() || keys.k_mac() != other.k_mac());
        let pkt = encode(&keys, epoch, &fields);
        prop_assert!(decode_verify(&other, epoch, &pkt).is_err());
    }

    /// Random 13-byte input never panics and (except with probability
    /// ≈ 2⁻⁷², i.e. never in practice) never verifies.
    #[test]
    fn random_packets_never_panic_nor_verify(
        keys in any_keys(), epoch in any::<u64>(), pkt in any::<[u8; PACKET_LEN]>(),
    ) {
        prop_assert!(decode_verify(&keys, epoch, &pkt).is_err());
    }

    #[test]
    fn observation_parse_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        if let Ok(record) = ObservationRecord::parse(&bytes) {
            let encoded = record.to_bytes();
            prop_assert_eq!(encoded.as_slice(), bytes.as_slice());
        }
    }
}
