//! 27-byte observation record a relay phone stores and uploads for every
//! beacon it hears (CLAUDE.md §6.3), plus the deterministic IDs that make
//! uploads idempotent and receipts verifiable on the phone.
//!
//! ```text
//! beacon(13) ‖ rx_time u32 ‖ rx_lat i32 (1e-7°) ‖ rx_lon i32 (1e-7°) ‖ rssi i8 ‖ flags u8
//! ```
//! All integers are big-endian. The record lives here (not in `gfc-ledger`)
//! because Android needs the same encoding through `gfc-ffi`, which may only
//! depend on `gfc-protocol` (CLAUDE.md §4.1).

use sha2::{Digest, Sha256};

use crate::codec::PACKET_LEN;
use crate::error::ProtocolError;

/// Encoded size of an [`ObservationRecord`].
pub const OBSERVATION_RECORD_LEN: usize = 27;

/// Size of [`beacon_id`] and [`observation_id`] (truncated SHA-256).
pub const ID_LEN: usize = 16;

const MAX_LAT_E7: i32 = 900_000_000;
const MAX_LON_E7: i32 = 1_800_000_000;

/// One reception of a beacon by a relay device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ObservationRecord {
    /// The 13-byte beacon exactly as received.
    pub beacon: [u8; PACKET_LEN],
    /// Reception time, Unix seconds (UTC) from the relay's clock.
    pub rx_time: u32,
    /// Relay GPS latitude in units of 1e-7 degree.
    pub rx_lat_e7: i32,
    /// Relay GPS longitude in units of 1e-7 degree.
    pub rx_lon_e7: i32,
    /// Received signal strength, dBm.
    pub rssi: i8,
    /// Reserved for relay-side flags; carried opaquely in v1.
    pub flags: u8,
}

impl ObservationRecord {
    /// Encodes to the 27-byte wire format.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; OBSERVATION_RECORD_LEN] {
        let mut out = [0u8; OBSERVATION_RECORD_LEN];
        out[0..13].copy_from_slice(&self.beacon);
        out[13..17].copy_from_slice(&self.rx_time.to_be_bytes());
        out[17..21].copy_from_slice(&self.rx_lat_e7.to_be_bytes());
        out[21..25].copy_from_slice(&self.rx_lon_e7.to_be_bytes());
        out[25] = self.rssi.to_be_bytes()[0];
        out[26] = self.flags;
        out
    }

    /// Parses and validates the wire format.
    ///
    /// # Errors
    /// [`ProtocolError::InvalidLength`] unless `bytes.len() == 27`;
    /// [`ProtocolError::CoordinateOutOfRange`] for |lat| > 90° or |lon| > 180°.
    pub fn parse(bytes: &[u8]) -> Result<Self, ProtocolError> {
        let Ok(b) = <&[u8; OBSERVATION_RECORD_LEN]>::try_from(bytes) else {
            return Err(ProtocolError::InvalidLength {
                expected: OBSERVATION_RECORD_LEN,
                actual: bytes.len(),
            });
        };
        let record = Self {
            beacon: [
                b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12],
            ],
            rx_time: u32::from_be_bytes([b[13], b[14], b[15], b[16]]),
            rx_lat_e7: i32::from_be_bytes([b[17], b[18], b[19], b[20]]),
            rx_lon_e7: i32::from_be_bytes([b[21], b[22], b[23], b[24]]),
            rssi: i8::from_be_bytes([b[25]]),
            flags: b[26],
        };
        record.validate()?;
        Ok(record)
    }

    /// Checks coordinate ranges.
    ///
    /// # Errors
    /// [`ProtocolError::CoordinateOutOfRange`] for |lat| > 90° or |lon| > 180°.
    pub const fn validate(&self) -> Result<(), ProtocolError> {
        if self.rx_lat_e7 < -MAX_LAT_E7
            || self.rx_lat_e7 > MAX_LAT_E7
            || self.rx_lon_e7 < -MAX_LON_E7
            || self.rx_lon_e7 > MAX_LON_E7
        {
            return Err(ProtocolError::CoordinateOutOfRange);
        }
        Ok(())
    }

    /// [`beacon_id`] of the carried beacon.
    #[must_use]
    pub fn beacon_id(&self) -> [u8; ID_LEN] {
        beacon_id(&self.beacon)
    }

    /// [`observation_id`] of this reception by `relay_device_id`.
    #[must_use]
    pub fn observation_id(&self, relay_device_id: &[u8; 16]) -> [u8; ID_LEN] {
        observation_id(&self.beacon, relay_device_id, self.rx_time)
    }
}

/// `beacon_id = SHA-256(beacon)[..16]`.
#[must_use]
pub fn beacon_id(beacon: &[u8; PACKET_LEN]) -> [u8; ID_LEN] {
    truncate16(&Sha256::digest(beacon))
}

/// `observation_id = SHA-256(beacon ‖ relay_device_id ‖ rx_time_u32_be)[..16]`
/// where `relay_device_id` is the 16-byte UUID (RFC 9562 byte order).
#[must_use]
pub fn observation_id(
    beacon: &[u8; PACKET_LEN],
    relay_device_id: &[u8; 16],
    rx_time: u32,
) -> [u8; ID_LEN] {
    let mut h = Sha256::new();
    h.update(beacon);
    h.update(relay_device_id);
    h.update(rx_time.to_be_bytes());
    truncate16(&h.finalize())
}

fn truncate16(digest: &[u8]) -> [u8; ID_LEN] {
    let mut id = [0u8; ID_LEN];
    for (dst, src) in id.iter_mut().zip(digest) {
        *dst = *src;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ObservationRecord {
        ObservationRecord {
            beacon: [0xA5; PACKET_LEN],
            rx_time: 1_796_860_800,
            rx_lat_e7: -3_808_000,
            rx_lon_e7: 1_004_736_000,
            rssi: -87,
            flags: 0,
        }
    }

    #[test]
    fn roundtrip_and_layout() {
        let r = sample();
        let b = r.to_bytes();
        assert_eq!(b.len(), 27);
        assert_eq!(&b[0..13], &[0xA5; 13]);
        assert_eq!(&b[13..17], &1_796_860_800u32.to_be_bytes());
        assert_eq!(b[25], 0xA9); // -87 as two's complement
        assert_eq!(ObservationRecord::parse(&b), Ok(r));
    }

    #[test]
    fn parse_rejects_bad_input() {
        let b = sample().to_bytes();
        assert_eq!(
            ObservationRecord::parse(&b[..26]),
            Err(ProtocolError::InvalidLength {
                expected: 27,
                actual: 26
            })
        );
        let mut bad = sample();
        bad.rx_lat_e7 = 900_000_001;
        assert_eq!(
            ObservationRecord::parse(&bad.to_bytes()),
            Err(ProtocolError::CoordinateOutOfRange)
        );
        bad.rx_lat_e7 = 0;
        bad.rx_lon_e7 = i32::MIN;
        assert_eq!(bad.validate(), Err(ProtocolError::CoordinateOutOfRange));
    }

    #[test]
    fn ids_are_deterministic_and_distinct() {
        let r = sample();
        let relay_a = [1u8; 16];
        let relay_b = [2u8; 16];
        assert_eq!(r.observation_id(&relay_a), r.observation_id(&relay_a));
        assert_ne!(r.observation_id(&relay_a), r.observation_id(&relay_b));
        let mut later = r;
        later.rx_time += 1;
        assert_ne!(r.observation_id(&relay_a), later.observation_id(&relay_a));
        // Same beacon heard twice → same beacon_id.
        assert_eq!(r.beacon_id(), later.beacon_id());
        // SHA-256("") prefix sanity check against the published digest.
        assert_eq!(
            truncate16(&Sha256::digest(b"")),
            [
                0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
                0xb9, 0x24
            ]
        );
    }
}
