//! # gfc-protocol Ã¢â‚¬â€ GFC beacon protocol v1
//!
//! The 13-byte (104-bit) BLE beacon every hiker's phone advertises, plus the
//! wire formats shared by the phone and the server. Specification:
//! `docs/PROTOCOL.md` (mirrors CLAUDE.md Ã‚Â§6.1).
//!
//! - **Rotating pseudonym** (`pid`, 32 bit) Ã¢â‚¬â€ changes every 15-minute epoch.
//! - **Encrypted payload** (30 bit) Ã¢â‚¬â€ epoch bits, minute, trail position, status.
//! - **Truncated AES-CMAC** (40 bit) Ã¢â‚¬â€ encrypt-then-MAC over version, pid,
//!   ciphertext and the full 64-bit epoch.
//!
//! Security claim (and only this claim): a blind forgery succeeds with
//! probability 2Ã¢ÂÂ»Ã¢ÂÂ´Ã¢ÂÂ° per attempt, which is acceptable **only together with**
//! rate-limiting of failed verifications and plausibility checks on the
//! server. The beacon is not "unforgeable".
//!
//! This crate depends on no other GFC crate and is `no_std`, so the exact same
//! code runs on the server (`gfc-ledger`), in the simulator (`gfc-sim`) and on
//! Android (`gfc-ffi` Ã¢â€ â€™ Kotlin).
//!
//! ```
//! use gfc_protocol::{BeaconFields, decode_verify, derive_device_key, derive_trip_keys, encode, epoch_of};
//!
//! let k_device = derive_device_key(&[0x42; 32], b"device-uuid-bytes");
//! let keys = derive_trip_keys(&k_device, b"trip-uuid-bytes!");
//! let epoch = epoch_of(1_796_860_800);
//! let fields = BeaconFields::new(17, 40, 6, 3)?.with_moving(true);
//!
//! let beacon: [u8; 13] = encode(&keys, epoch, &fields);
//! assert_eq!(decode_verify(&keys, epoch, &beacon)?, fields);
//! assert!(decode_verify(&keys, epoch + 1, &beacon).is_err()); // replay in another epoch
//! # Ok::<(), gfc_protocol::ProtocolError>(())
//! ```

#![cfg_attr(not(test), no_std)]

mod ble;
mod codec;
mod error;
mod fields;
mod fragment;
mod keys;
mod observation;
mod time;

pub use ble::{
    BLE_AD_LEN, BLE_AD_TYPE_MANUFACTURER_DATA, BLE_COMPANY_ID_TEST, ble_manufacturer_ad,
    parse_ble_manufacturer_ad,
};
pub use codec::{
    BeaconHeader, PACKET_LEN, VERSION_V1, decode_verify, encode, parse_header, pseudonym,
};
pub use error::ProtocolError;
pub use fields::{
    BeaconFields, MAX_BATTERY_LEVEL, MAX_MINUTE, MAX_OFFSET, MAX_SEG_NO, battery_level_from_pct,
    battery_pct_from_level, fraction_from_offset, offset_from_fraction,
};
pub use fragment::{
    EWS_FRAGMENT_COUNT, EWS_FRAGMENT_LEN, EWS_PAYLOAD_LEN, reassemble_ews_fragments,
    reassemble_ews_payload, split_ews_payload,
};
pub use keys::{BeaconKeys, derive_device_key, derive_trip_key, derive_trip_keys};
pub use observation::{
    ID_LEN, OBSERVATION_RECORD_LEN, ObservationRecord, beacon_id, observation_id,
};
pub use time::{EPOCH_SECS, MINUTE_SECS, beacon_unix_secs, epoch_of, epoch_window, minute_of};
