//! Log transparansi append-only berantai hash.
//!
//! Rencana (CLAUDE.md §6.2):
//! `entry_hash = SHA-256(prev_hash ‖ canonical(entry))`, signed tree head
//! berkala. Setiap penerbitan/pencabutan kunci dan setiap peringatan yang
//! ditandatangani masuk log. Fungsi verifikasi rantai dipakai halaman Audit
//! (juga diverifikasi ulang di browser).
//! Log transparansi append-only berantai hash (`CLAUDE.md` §6.2):
//! `entry_hash = SHA-256(prev_hash || canonical(entry))`.

use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;

use crate::cert::{ED25519_KEY_LEN, Ed25519Signer, verify_ed25519};
use crate::{TrustError, put_len_prefixed, put_str_verbatim, sha256_bytes};

/// Hash awal (genesis) sebelum entri ke-0.
pub const GENESIS_PREV_HASH: [u8; 32] = [0u8; 32];

/// Jenis peristiwa yang wajib dicatat dalam log transparansi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransparencyEvent {
    RegionKeyIssued {
        region_id: String,
        region_public_key: [u8; ED25519_KEY_LEN],
    },
    DeviceRegistered {
        device_id: [u8; 16],
        region_id: String,
    },
    RevocationPublished {
        seq_no: u64,
        revoked_devices: u32,
        revoked_trips: u32,
    },
    AlertSigned {
        alert_id: String,
        volcano_code: String,
        mode: String,
        payload_sha256: [u8; 32],
    },
}

impl TransparencyEvent {
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(96);
        match self {
            Self::RegionKeyIssued {
                region_id,
                region_public_key,
            } => {
                buf.push(0x01);
                put_str_verbatim(&mut buf, region_id);
                buf.extend_from_slice(region_public_key);
            }
            Self::DeviceRegistered {
                device_id,
                region_id,
            } => {
                buf.push(0x02);
                buf.extend_from_slice(device_id);
                put_str_verbatim(&mut buf, region_id);
            }
            Self::RevocationPublished {
                seq_no,
                revoked_devices,
                revoked_trips,
            } => {
                buf.push(0x03);
                buf.extend_from_slice(&seq_no.to_be_bytes());
                buf.extend_from_slice(&revoked_devices.to_be_bytes());
                buf.extend_from_slice(&revoked_trips.to_be_bytes());
            }
            Self::AlertSigned {
                alert_id,
                volcano_code,
                mode,
                payload_sha256,
            } => {
                buf.push(0x04);
                put_str_verbatim(&mut buf, alert_id);
                put_str_verbatim(&mut buf, volcano_code);
                put_str_verbatim(&mut buf, mode);
                buf.extend_from_slice(payload_sha256);
            }
        }
        buf
    }
}

/// Satu entri dalam rantai log transparansi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransparencyEntry {
    pub index: u64,
    pub timestamp: u64,
    pub prev_hash: [u8; 32],
    pub event: TransparencyEvent,
    pub entry_hash: [u8; 32],
}

impl TransparencyEntry {
    /// Menghitung ulang `entry_hash = SHA-256(prev_hash || canonical(entry))`.
    #[must_use]
    pub fn compute_hash(
        index: u64,
        timestamp: u64,
        prev_hash: &[u8; 32],
        event: &TransparencyEvent,
    ) -> [u8; 32] {
        let mut buf = Vec::with_capacity(160);
        buf.extend_from_slice(prev_hash);
        buf.extend_from_slice(b"GFC/v1/tlog-entry");
        buf.extend_from_slice(&index.to_be_bytes());
        buf.extend_from_slice(&timestamp.to_be_bytes());
        put_len_prefixed(&mut buf, &event.canonical_bytes());
        sha256_bytes(&buf)
    }
}

/// Kepala rantai (Signed Tree Head) berkala yang ditandatangani kunci akar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedTreeHead {
    pub tree_size: u64,
    pub head_hash: [u8; 32],
    pub signed_at: u64,
    pub signature: Vec<u8>,
}

impl SignedTreeHead {
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(64);
        buf.extend_from_slice(b"GFC/v1/sth");
        buf.extend_from_slice(&self.tree_size.to_be_bytes());
        buf.extend_from_slice(&self.head_hash);
        buf.extend_from_slice(&self.signed_at.to_be_bytes());
        buf
    }

    pub fn verify(&self, root_public_key: &[u8; ED25519_KEY_LEN]) -> Result<(), TrustError> {
        verify_ed25519(root_public_key, &self.canonical_bytes(), &self.signature)
    }
}

/// Log transparansi in-memory untuk pembangunan, tanda tangan STH, dan audit rantai.
#[derive(Debug, Default, Clone)]
pub struct TransparencyLog {
    entries: Vec<TransparencyEntry>,
}

impl TransparencyLog {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Menambahkan peristiwa baru ke ujung rantai.
    pub fn append(&mut self, timestamp: u64, event: TransparencyEvent) -> &TransparencyEntry {
        let index = u64::try_from(self.entries.len()).unwrap_or(u64::MAX);
        let prev_hash = self
            .entries
            .last()
            .map_or(GENESIS_PREV_HASH, |last| last.entry_hash);
        let entry_hash = TransparencyEntry::compute_hash(index, timestamp, &prev_hash, &event);
        self.entries.push(TransparencyEntry {
            index,
            timestamp,
            prev_hash,
            event,
            entry_hash,
        });
        // Elemen terakhir baru saja di-push pada baris di atas.
        &self.entries[self.entries.len() - 1]
    }

    #[must_use]
    pub fn entries(&self) -> &[TransparencyEntry] {
        &self.entries
    }

    #[must_use]
    pub fn head_hash(&self) -> [u8; 32] {
        self.entries
            .last()
            .map_or(GENESIS_PREV_HASH, |last| last.entry_hash)
    }

    /// Menerbitkan `SignedTreeHead` atas kondisi rantai saat ini.
    pub fn sign_tree_head(
        &self,
        signer: &Ed25519Signer,
        signed_at: u64,
    ) -> Result<SignedTreeHead, TrustError> {
        let tree_size = u64::try_from(self.entries.len()).unwrap_or(u64::MAX);
        let mut sth = SignedTreeHead {
            tree_size,
            head_hash: self.head_hash(),
            signed_at,
            signature: Vec::new(),
        };
        sth.signature = signer.sign(&sth.canonical_bytes())?;
        Ok(sth)
    }
}

/// Memverifikasi integritas seluruh rantai entri dan kecocokannya dengan `SignedTreeHead`.
pub fn verify_chain(
    entries: &[TransparencyEntry],
    sth: &SignedTreeHead,
    root_public_key: &[u8; ED25519_KEY_LEN],
) -> Result<(), TrustError> {
    sth.verify(root_public_key)?;

    let actual_len = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    if actual_len != sth.tree_size {
        return Err(TrustError::BrokenTransparencyChain { index: actual_len });
    }

    let mut expected_prev = GENESIS_PREV_HASH;
    for (pos, entry) in entries.iter().enumerate() {
        let expected_index = u64::try_from(pos).unwrap_or(u64::MAX);
        if entry.index != expected_index {
            return Err(TrustError::BrokenTransparencyChain {
                index: expected_index,
            });
        }
        if !bool::from(entry.prev_hash.ct_eq(&expected_prev)) {
            return Err(TrustError::BrokenTransparencyChain {
                index: expected_index,
            });
        }
        let recomputed = TransparencyEntry::compute_hash(
            entry.index,
            entry.timestamp,
            &entry.prev_hash,
            &entry.event,
        );
        if !bool::from(entry.entry_hash.ct_eq(&recomputed)) {
            return Err(TrustError::BrokenTransparencyChain {
                index: expected_index,
            });
        }
        expected_prev = entry.entry_hash;
    }

    if !bool::from(expected_prev.ct_eq(&sth.head_hash)) {
        return Err(TrustError::BrokenTransparencyChain {
            index: sth.tree_size,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparency_chain_verifies_and_detects_middle_tampering() {
        let root = Ed25519Signer::from_seed([0x55; 32]).unwrap();
        let mut log = TransparencyLog::new();

        log.append(
            1_000,
            TransparencyEvent::RegionKeyIssued {
                region_id: "tn-bromo".to_owned(),
                region_public_key: [0x77; 32],
            },
        );
        log.append(
            1_010,
            TransparencyEvent::DeviceRegistered {
                device_id: [0x88; 16],
                region_id: "tn-bromo".to_owned(),
            },
        );
        log.append(
            1_020,
            TransparencyEvent::AlertSigned {
                alert_id: "alert-01".to_owned(),
                volcano_code: "BRO".to_owned(),
                mode: "LIVE".to_owned(),
                payload_sha256: [0x99; 32],
            },
        );

        let sth = log.sign_tree_head(&root, 1_025).unwrap();
        assert!(verify_chain(log.entries(), &sth, &root.public_key()).is_ok());

        // Manipulasi entri tengah (indeks 1) -> audit rantai langsung mendeteksi
        let mut tampered = log.entries().to_vec();
        tampered[1].timestamp = 9_999;
        assert!(matches!(
            verify_chain(&tampered, &sth, &root.public_key()),
            Err(TrustError::BrokenTransparencyChain { index: 1 })
        ));
    }
}
