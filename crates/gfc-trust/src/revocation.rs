//! Daftar pencabutan perangkat & perjalanan.
//!
//! Rencana (CLAUDE.md §6.2): daftar ditandatangani dan bernomor urut monoton,
//! disebarkan lewat `GET /api/v1/sync` dan mesh. Beacon/batch dari perangkat
//! atau trip yang dicabut ditolak ledger dengan alasan `revoked`.
//! Daftar pencabutan perangkat & perjalanan bernomor urut monoton (CLAUDE.md §6.2).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::TrustError;
use crate::cert::{ED25519_KEY_LEN, Ed25519Signer, verify_ed25519};

/// Daftar pencabutan yang ditandatangani kunci akar/wilayah dan disebarkan
/// melalui `/api/v1/sync` serta mesh BLE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationList {
    pub seq_no: u64,
    pub published_at: u64,
    pub revoked_device_ids: BTreeSet<[u8; 16]>,
    pub revoked_trip_ids: BTreeSet<[u8; 16]>,
    pub signature: Vec<u8>,
}

impl RevocationList {
    /// Membuat dan menandatangani daftar pencabutan baru.
    pub fn issue(
        signer: &Ed25519Signer,
        seq_no: u64,
        published_at: u64,
        revoked_device_ids: BTreeSet<[u8; 16]>,
        revoked_trip_ids: BTreeSet<[u8; 16]>,
    ) -> Result<Self, TrustError> {
        let mut list = Self {
            seq_no,
            published_at,
            revoked_device_ids,
            revoked_trip_ids,
            signature: Vec::new(),
        };
        list.signature = signer.sign(&list.canonical_bytes())?;
        Ok(list)
    }

    /// Encoding kanonik deterministik (BTreeSet menjaga urutan terurut).
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(
            64 + (self.revoked_device_ids.len() + self.revoked_trip_ids.len()) * 16,
        );
        buf.extend_from_slice(b"GFC/v1/revocation-list");
        buf.extend_from_slice(&self.seq_no.to_be_bytes());
        buf.extend_from_slice(&self.published_at.to_be_bytes());

        let dev_count = u32::try_from(self.revoked_device_ids.len()).unwrap_or(u32::MAX);
        buf.extend_from_slice(&dev_count.to_be_bytes());
        for dev_id in &self.revoked_device_ids {
            buf.extend_from_slice(dev_id);
        }

        let trip_count = u32::try_from(self.revoked_trip_ids.len()).unwrap_or(u32::MAX);
        buf.extend_from_slice(&trip_count.to_be_bytes());
        for trip_id in &self.revoked_trip_ids {
            buf.extend_from_slice(trip_id);
        }
        buf
    }

    /// Memverifikasi tanda tangan Ed25519 pada daftar pencabutan.
    pub fn verify(&self, public_key: &[u8; ED25519_KEY_LEN]) -> Result<(), TrustError> {
        verify_ed25519(public_key, &self.canonical_bytes(), &self.signature)
    }

    #[must_use]
    pub fn is_device_revoked(&self, device_id: &[u8; 16]) -> bool {
        self.revoked_device_ids.contains(device_id)
    }

    #[must_use]
    pub fn is_trip_revoked(&self, trip_id: &[u8; 16]) -> bool {
        self.revoked_trip_ids.contains(trip_id)
    }
}

/// Penyimpan status revokasi lokal dengan perlindungan anti-rollback `seq_no`.
#[derive(Debug, Clone)]
pub struct RevocationState {
    current: RevocationList,
}

impl RevocationState {
    /// Memulai state dengan daftar revokasi awal yang telah terverifikasi.
    pub fn new(
        initial: RevocationList,
        public_key: &[u8; ED25519_KEY_LEN],
    ) -> Result<Self, TrustError> {
        initial.verify(public_key)?;
        Ok(Self { current: initial })
    }

    /// Menerapkan pembaruan daftar pencabutan hanya jika tanda tangan valid
    /// dan `incoming.seq_no > current.seq_no`.
    pub fn apply_update(
        &mut self,
        incoming: RevocationList,
        public_key: &[u8; ED25519_KEY_LEN],
    ) -> Result<(), TrustError> {
        incoming.verify(public_key)?;
        if incoming.seq_no <= self.current.seq_no {
            return Err(TrustError::StaleRevocationSequence {
                current: self.current.seq_no,
                incoming: incoming.seq_no,
            });
        }
        self.current = incoming;
        Ok(())
    }

    #[must_use]
    pub const fn current(&self) -> &RevocationList {
        &self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revocation_enforces_monotonic_sequence() {
        let signer = Ed25519Signer::from_seed([0x44; 32]).unwrap();
        let dev_bad = [0x01; 16];
        let trip_bad = [0x02; 16];

        let v1 = RevocationList::issue(
            &signer,
            1,
            1_000,
            BTreeSet::from([dev_bad]),
            BTreeSet::new(),
        )
        .unwrap();
        let mut state = RevocationState::new(v1, &signer.public_key()).unwrap();
        assert!(state.current().is_device_revoked(&dev_bad));
        assert!(!state.current().is_trip_revoked(&trip_bad));

        // Rollback ke seq_no 1 ditolak
        let replay_v1 = RevocationList::issue(
            &signer,
            1,
            1_050,
            BTreeSet::new(),
            BTreeSet::new(),
        )
        .unwrap();
        assert!(matches!(
            state.apply_update(replay_v1, &signer.public_key()),
            Err(TrustError::StaleRevocationSequence { current: 1, incoming: 1 })
        ));

        // Pembaruan seq_no 2 diterima
        let v2 = RevocationList::issue(
            &signer,
            2,
            1_100,
            BTreeSet::from([dev_bad]),
            BTreeSet::from([trip_bad]),
        )
        .unwrap();
        assert!(state.apply_update(v2, &signer.public_key()).is_ok());
        assert!(state.current().is_trip_revoked(&trip_bad));
    }
}