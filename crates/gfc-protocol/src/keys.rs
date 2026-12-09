//! Key hierarchy for beacons (HKDF-SHA256, CLAUDE.md §6.1/§6.2).
//!
//! ```text
//! K_device = HKDF(ikm = K_device_master, salt = "GFC/v1/device", info = device_id)  → 16 B
//! K_trip   = HKDF(ikm = K_device,        salt = "GFC/v1/trip",   info = trip_id)    → 32 B
//! K_id | K_enc | K_mac
//!          = HKDF(ikm = K_trip,          salt = "GFC/v1/beacon", info = "id"|"enc"|"mac") → 16 B each
//! ```
//!
//! `device_id` and `trip_id` are passed as raw bytes; GFC uses the 16-byte
//! UUID (RFC 9562 byte order). The server holds only `K_device_master` and
//! always re-derives `K_trip`; the phone receives `K_trip` once at activation
//! and keeps it wrapped by an Android Keystore key.

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

const SALT_DEVICE: &[u8] = b"GFC/v1/device";
const SALT_TRIP: &[u8] = b"GFC/v1/trip";
const SALT_BEACON: &[u8] = b"GFC/v1/beacon";

/// The three AES-128 keys of one trip. Zeroized on drop; `Debug` never
/// prints key material.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct BeaconKeys {
    k_id: [u8; 16],
    k_enc: [u8; 16],
    k_mac: [u8; 16],
}

impl BeaconKeys {
    /// Derives `K_id`, `K_enc`, `K_mac` from a 32-byte trip key.
    #[must_use]
    pub fn from_trip_key(k_trip: &[u8; 32]) -> Self {
        let mut keys = Self {
            k_id: [0; 16],
            k_enc: [0; 16],
            k_mac: [0; 16],
        };
        hkdf_sha256(SALT_BEACON, k_trip, b"id", &mut keys.k_id);
        hkdf_sha256(SALT_BEACON, k_trip, b"enc", &mut keys.k_enc);
        hkdf_sha256(SALT_BEACON, k_trip, b"mac", &mut keys.k_mac);
        keys
    }

    /// Builds keys from raw bytes (test vectors, FFI).
    #[must_use]
    pub const fn from_bytes(k_id: &[u8; 16], k_enc: &[u8; 16], k_mac: &[u8; 16]) -> Self {
        Self {
            k_id: *k_id,
            k_enc: *k_enc,
            k_mac: *k_mac,
        }
    }

    /// Raw `K_id` (pseudonym key). Sensitive: do not log.
    #[must_use]
    pub const fn k_id(&self) -> &[u8; 16] {
        &self.k_id
    }

    /// Raw `K_enc` (keystream key). Sensitive: do not log.
    #[must_use]
    pub const fn k_enc(&self) -> &[u8; 16] {
        &self.k_enc
    }

    /// Raw `K_mac` (AES-CMAC key). Sensitive: do not log.
    #[must_use]
    pub const fn k_mac(&self) -> &[u8; 16] {
        &self.k_mac
    }
}

impl core::fmt::Debug for BeaconKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BeaconKeys").finish_non_exhaustive()
    }
}

/// `K_device = HKDF-SHA256(ikm = master, salt = "GFC/v1/device", info = device_id)`, 16 bytes.
#[must_use]
pub fn derive_device_key(master: &[u8; 32], device_id: &[u8]) -> Zeroizing<[u8; 16]> {
    let mut k_device = Zeroizing::new([0u8; 16]);
    hkdf_sha256(SALT_DEVICE, master, device_id, k_device.as_mut());
    k_device
}

/// `K_trip = HKDF-SHA256(ikm = K_device, salt = "GFC/v1/trip", info = trip_id)`, 32 bytes.
#[must_use]
pub fn derive_trip_key(k_device: &[u8; 16], trip_id: &[u8]) -> Zeroizing<[u8; 32]> {
    let mut k_trip = Zeroizing::new([0u8; 32]);
    hkdf_sha256(SALT_TRIP, k_device, trip_id, k_trip.as_mut());
    k_trip
}

/// `K_device` + `trip_id` → beacon keys (via `K_trip`, which is zeroized).
#[must_use]
pub fn derive_trip_keys(k_device: &[u8; 16], trip_id: &[u8]) -> BeaconKeys {
    BeaconKeys::from_trip_key(&derive_trip_key(k_device, trip_id))
}

/// HKDF-SHA256 extract-then-expand into `okm`.
///
/// Every caller in this module passes a 16- or 32-byte buffer, far below the
/// HKDF limit of 255 × 32 = 8160 bytes, so `expand` cannot fail.
#[expect(
    clippy::expect_used,
    reason = "HKDF-Expand only fails for outputs > 8160 bytes; all callers are private and use 16 or 32"
)]
fn hkdf_sha256(salt: &[u8], ikm: &[u8], info: &[u8], okm: &mut [u8]) {
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, okm)
        .expect("HKDF-SHA256 output of at most 32 bytes is always valid");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> std::vec::Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 5869 test case 1 — checks our HKDF wrapper against the standard.
    #[test]
    fn hkdf_matches_rfc5869_case1() {
        let ikm = hex("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b");
        let salt = hex("000102030405060708090a0b0c");
        let info = hex("f0f1f2f3f4f5f6f7f8f9");
        let mut okm = [0u8; 42];
        hkdf_sha256(&salt, &ikm, &info, &mut okm);
        assert_eq!(
            okm.as_slice(),
            hex(
                "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
            )
        );
    }

    #[test]
    fn hierarchy_separates_domains() {
        let master = [7u8; 32];
        let dev_a = derive_device_key(&master, b"device-a");
        let dev_b = derive_device_key(&master, b"device-b");
        assert_ne!(*dev_a, *dev_b);
        let trip_1 = derive_trip_keys(&dev_a, b"trip-1");
        let trip_2 = derive_trip_keys(&dev_a, b"trip-2");
        assert_ne!(trip_1.k_id(), trip_2.k_id());
        // The three beacon keys of one trip are independent.
        assert_ne!(trip_1.k_id(), trip_1.k_enc());
        assert_ne!(trip_1.k_enc(), trip_1.k_mac());
        // Composition equals the two-step derivation.
        let k_trip = derive_trip_key(&dev_a, b"trip-1");
        assert_eq!(BeaconKeys::from_trip_key(&k_trip).k_mac(), trip_1.k_mac());
    }

    #[test]
    fn debug_hides_key_material() {
        let keys = BeaconKeys::from_bytes(&[0xAB; 16], &[0xCD; 16], &[0xEF; 16]);
        let shown = std::format!("{keys:?}");
        assert_eq!(shown, "BeaconKeys { .. }");
    }
}
