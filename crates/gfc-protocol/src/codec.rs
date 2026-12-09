//! Beacon v1 codec: 13 bytes = 104 bits, big-endian, MSB-first.
//!
//! ```text
//! bit 103                                                                  bit 0
//! ┌─────┬──────────┬──────────────────────────────────────────┬──────────────┐
//! │ ver │   pid    │        ciphertext (time ‖ pos ‖ status)  │     mac      │
//! │  2  │    32    │             7 + 16 + 7 = 30              │      40      │
//! └─────┴──────────┴──────────────────────────────────────────┴──────────────┘
//! ```
//!
//! - `pid    = trunc32(AES-128(K_id, epoch_u64_be ‖ 0x00×8))`
//! - `ks30   = top 30 bits of AES-128(K_enc, pid_be ‖ epoch_u64_be ‖ 00 00 00 01)`
//! - `ct30   = plaintext30 XOR ks30`
//! - `mac    = trunc40(AES-CMAC(K_mac, "GFC1" ‖ ver(1 B) ‖ pid_be(4) ‖ ct30_be(4) ‖ epoch_u64_be(8)))`
//!
//! The full 64-bit epoch is never transmitted; it is bound by the MAC and
//! its low 3 bits travel encrypted inside the plaintext.

use aes::Aes128;
use aes::cipher::{BlockCipherEncrypt, KeyInit};
use cmac::{Cmac, Mac};
use subtle::ConstantTimeEq;

use crate::error::ProtocolError;
use crate::fields::BeaconFields;
use crate::keys::BeaconKeys;

/// Beacon length in bytes (104 bits).
pub const PACKET_LEN: usize = 13;

/// Value of the 2-bit version field for protocol v1.
pub const VERSION_V1: u8 = 0b01;

/// Domain-separation prefix of the MAC input.
const MAC_DOMAIN: &[u8; 4] = b"GFC1";

const MASK30: u32 = (1 << 30) - 1;
const MASK40: u64 = (1 << 40) - 1;

// Bit offsets inside the 104-bit value (LSB = bit 0).
const SHIFT_VER: u32 = 102;
const SHIFT_PID: u32 = 70;
const SHIFT_CT: u32 = 40;

/// Cleartext part of a beacon, readable without keys. The server looks
/// `pid` up in its precomputed `pid → (trip, epoch)` table before verifying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BeaconHeader {
    /// 2-bit protocol version (`0b01` for v1).
    pub version: u8,
    /// Rotating 32-bit pseudonym.
    pub pid: u32,
}

/// All four wire fields of a beacon, still encrypted/unverified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RawPacket {
    ver: u8,
    pid: u32,
    ct30: u32,
    mac40: u64,
}

impl RawPacket {
    /// Packs into the top 104 bits of a `u128` and returns its 13 high bytes.
    fn to_bytes(self) -> [u8; PACKET_LEN] {
        let value: u128 = (u128::from(self.ver & 0b11) << SHIFT_VER)
            | (u128::from(self.pid) << SHIFT_PID)
            | (u128::from(self.ct30 & MASK30) << SHIFT_CT)
            | u128::from(self.mac40 & MASK40);
        let wide = (value << 24).to_be_bytes();
        let mut out = [0u8; PACKET_LEN];
        out.copy_from_slice(&wide[..PACKET_LEN]);
        out
    }

    fn from_bytes(pkt: &[u8; PACKET_LEN]) -> Self {
        let mut wide = [0u8; 16];
        wide[..PACKET_LEN].copy_from_slice(pkt);
        let value = u128::from_be_bytes(wide) >> 24;
        // Each field is masked to its width before the narrowing cast.
        Self {
            ver: ((value >> SHIFT_VER) & 0b11) as u8,
            pid: ((value >> SHIFT_PID) & 0xFFFF_FFFF) as u32,
            ct30: ((value >> SHIFT_CT) & u128::from(MASK30)) as u32,
            mac40: (value & u128::from(MASK40)) as u64,
        }
    }
}

/// Reads version and pseudonym without any key.
#[must_use]
pub fn parse_header(pkt: &[u8; PACKET_LEN]) -> BeaconHeader {
    let raw = RawPacket::from_bytes(pkt);
    BeaconHeader {
        version: raw.ver,
        pid: raw.pid,
    }
}

/// Rotating pseudonym of a trip at `epoch`:
/// `trunc32(AES-128-ECB(K_id, epoch_u64_be ‖ 0x00×8))`.
#[must_use]
pub fn pseudonym(keys: &BeaconKeys, epoch: u64) -> u32 {
    let mut block = [0u8; 16];
    block[..8].copy_from_slice(&epoch.to_be_bytes());
    aes128_encrypt(keys.k_id(), &mut block);
    u32::from_be_bytes([block[0], block[1], block[2], block[3]])
}

/// Encodes and authenticates a beacon for `epoch`.
///
/// Infallible: [`BeaconFields`] can only hold in-range values.
#[must_use]
pub fn encode(keys: &BeaconKeys, epoch: u64, fields: &BeaconFields) -> [u8; PACKET_LEN] {
    let pid = pseudonym(keys, epoch);
    let ct30 = fields.to_plaintext30(epoch) ^ keystream30(keys.k_enc(), pid, epoch);
    let mac40 = mac40(keys.k_mac(), VERSION_V1, pid, ct30, epoch);
    RawPacket {
        ver: VERSION_V1,
        pid,
        ct30,
        mac40,
    }
    .to_bytes()
}

/// Verifies and decrypts a beacon claimed to be from these `keys` at `epoch`.
///
/// Checks, in order: version → pseudonym → MAC (constant-time) → decrypted
/// epoch bits → field ranges. Does not panic for any input.
///
/// # Errors
/// [`ProtocolError::UnsupportedVersion`], [`ProtocolError::PseudonymMismatch`],
/// [`ProtocolError::BadMac`], [`ProtocolError::EpochMismatch`] or
/// [`ProtocolError::FieldOutOfRange`] (minute 15).
pub fn decode_verify(
    keys: &BeaconKeys,
    epoch: u64,
    pkt: &[u8; PACKET_LEN],
) -> Result<BeaconFields, ProtocolError> {
    let raw = RawPacket::from_bytes(pkt);
    if raw.ver != VERSION_V1 {
        return Err(ProtocolError::UnsupportedVersion(raw.ver));
    }
    // The pseudonym is public, so a plain comparison leaks nothing secret.
    if raw.pid != pseudonym(keys, epoch) {
        return Err(ProtocolError::PseudonymMismatch);
    }
    let expected = mac40(keys.k_mac(), raw.ver, raw.pid, raw.ct30, epoch);
    if !bool::from(expected.ct_eq(&raw.mac40)) {
        return Err(ProtocolError::BadMac);
    }
    let plaintext = raw.ct30 ^ keystream30(keys.k_enc(), raw.pid, epoch);
    let (epoch_lo3, fields) = BeaconFields::from_plaintext30(plaintext);
    if u64::from(epoch_lo3) != epoch & 0b111 {
        return Err(ProtocolError::EpochMismatch);
    }
    fields.check_ranges()
}

fn aes128_encrypt(key: &[u8; 16], block: &mut [u8; 16]) {
    Aes128::new(key.into()).encrypt_block(block.into());
}

/// Top 30 bits of `AES-128(K_enc, pid_be(4) ‖ epoch_u64_be(8) ‖ 00 00 00 01)`.
fn keystream30(k_enc: &[u8; 16], pid: u32, epoch: u64) -> u32 {
    let mut block = [0u8; 16];
    block[..4].copy_from_slice(&pid.to_be_bytes());
    block[4..12].copy_from_slice(&epoch.to_be_bytes());
    block[12..].copy_from_slice(&[0, 0, 0, 1]);
    aes128_encrypt(k_enc, &mut block);
    u32::from_be_bytes([block[0], block[1], block[2], block[3]]) >> 2
}

/// First 40 bits of AES-CMAC over the 21-byte MAC input.
fn mac40(k_mac: &[u8; 16], ver: u8, pid: u32, ct30: u32, epoch: u64) -> u64 {
    let mut msg = [0u8; 21];
    msg[..4].copy_from_slice(MAC_DOMAIN);
    msg[4] = ver;
    msg[5..9].copy_from_slice(&pid.to_be_bytes());
    // ct30 right-aligned in 4 bytes (top 2 bits zero).
    msg[9..13].copy_from_slice(&(ct30 & MASK30).to_be_bytes());
    msg[13..].copy_from_slice(&epoch.to_be_bytes());

    let mut mac = <Cmac<Aes128> as KeyInit>::new(k_mac.into());
    mac.update(&msg);
    let tag = mac.finalize().into_bytes();
    u64::from_be_bytes([0, 0, 0, tag[0], tag[1], tag[2], tag[3], tag[4]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> BeaconKeys {
        BeaconKeys::from_bytes(&[1; 16], &[2; 16], &[3; 16])
    }

    fn fields() -> BeaconFields {
        BeaconFields::new(700, 21, 6, 11).unwrap().with_moving(true)
    }

    /// FIPS-197 Appendix C.1 — checks the AES-128 wrapper and byte order.
    #[test]
    fn aes128_matches_fips197() {
        let key: [u8; 16] = core::array::from_fn(|i| i as u8);
        let mut block = [
            0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ];
        aes128_encrypt(&key, &mut block);
        assert_eq!(
            block,
            [
                0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4,
                0xc5, 0x5a
            ]
        );
    }

    /// RFC 4493 example 2 (16-byte message) — checks the CMAC wrapper.
    #[test]
    fn cmac_matches_rfc4493() {
        let key = [
            0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf,
            0x4f, 0x3c,
        ];
        let msg = [
            0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93,
            0x17, 0x2a,
        ];
        let mut mac = <Cmac<Aes128> as KeyInit>::new((&key).into());
        mac.update(&msg);
        assert_eq!(
            mac.finalize().into_bytes().as_slice(),
            &[
                0x07, 0x0a, 0x16, 0xb4, 0x6b, 0x4d, 0x41, 0x44, 0xf7, 0x9b, 0xdd, 0x9d, 0xd0, 0x4a,
                0x28, 0x7c
            ]
        );
    }

    #[test]
    fn raw_packet_bit_layout() {
        let raw = RawPacket {
            ver: 0b01,
            pid: 0xDEAD_BEEF,
            ct30: 0x2AAA_AAAA, // 10 1010 ... (30 bits)
            mac40: 0xFF_0000_00FF,
        };
        let b = raw.to_bytes();
        // ver = top 2 bits of byte 0.
        assert_eq!(b[0] >> 6, 0b01);
        // pid occupies bits 101..70 → starts 2 bits into byte 0.
        let pid = (u64::from_be_bytes([0, 0, 0, b[0], b[1], b[2], b[3], b[4]]) >> 6) & 0xFFFF_FFFF;
        assert_eq!(pid, 0xDEAD_BEEF);
        // mac = last 5 bytes exactly.
        assert_eq!(&b[8..], &[0xFF, 0x00, 0x00, 0x00, 0xFF]);
        assert_eq!(RawPacket::from_bytes(&b), raw);
        assert_eq!(
            parse_header(&b),
            BeaconHeader {
                version: 1,
                pid: 0xDEAD_BEEF
            }
        );
    }

    #[test]
    fn roundtrip() {
        let pkt = encode(&keys(), 123_456, &fields());
        assert_eq!(decode_verify(&keys(), 123_456, &pkt), Ok(fields()));
        assert_eq!(parse_header(&pkt).pid, pseudonym(&keys(), 123_456));
    }

    #[test]
    fn every_single_bit_flip_is_rejected() {
        let pkt = encode(&keys(), 42, &fields());
        for bit in 0..PACKET_LEN * 8 {
            let mut bad = pkt;
            bad[bit / 8] ^= 0x80 >> (bit % 8);
            let err = decode_verify(&keys(), 42, &bad).unwrap_err();
            let expected = match bit {
                0..=1 => "unsupported_version",
                2..=33 => "pseudonym_mismatch",
                _ => "bad_mac",
            };
            assert_eq!(err.code(), expected, "bit {bit}");
        }
    }

    /// The MAC binds the full 64-bit epoch: even if an attacker knew the
    /// pseudonym of a later epoch with the same low 3 bits, the old
    /// ciphertext + MAC would not verify there.
    #[test]
    fn mac_binds_full_epoch() {
        let pkt = encode(&keys(), 1_000, &fields());
        let mut raw = RawPacket::from_bytes(&pkt);
        raw.pid = pseudonym(&keys(), 1_008); // 1_008 & 7 == 1_000 & 7
        assert_eq!(
            decode_verify(&keys(), 1_008, &raw.to_bytes()),
            Err(ProtocolError::BadMac)
        );
    }

    /// Packets authenticated with the right key but carrying wrong epoch bits
    /// or minute 15 are rejected after the MAC check.
    #[test]
    fn rejects_authentic_but_malformed_plaintext() {
        let k = keys();
        let epoch = 77;
        let craft = |pt30: u32| {
            let pid = pseudonym(&k, epoch);
            let ct30 = pt30 ^ keystream30(k.k_enc(), pid, epoch);
            RawPacket {
                ver: VERSION_V1,
                pid,
                ct30,
                mac40: mac40(k.k_mac(), VERSION_V1, pid, ct30, epoch),
            }
            .to_bytes()
        };
        let good = fields().to_plaintext30(epoch);
        assert_eq!(decode_verify(&k, epoch, &craft(good)), Ok(fields()));

        let wrong_epoch_bits = good ^ (0b001 << 27);
        assert_eq!(
            decode_verify(&k, epoch, &craft(wrong_epoch_bits)),
            Err(ProtocolError::EpochMismatch)
        );

        let minute_15 = (good & !(0xF << 23)) | (15 << 23);
        assert_eq!(
            decode_verify(&k, epoch, &craft(minute_15)),
            Err(ProtocolError::FieldOutOfRange {
                field: "minute",
                value: 15,
                max: 14
            })
        );
    }
}
