//! Tanda terima *custody transfer* berbasis Merkle tree (CLAUDE.md §6.3).
//!
//! Server mengembalikan `merkle_root` dari seluruh `observation_id` yang
//! diterima dalam satu bundel + jumlah diterima/ditolak + `server_time`,
//! ditandatangani Ed25519. Ponsel baru menghapus bundel lokal setelah tanda
//! terima terverifikasi.

use gfc_protocol::ID_LEN;
use gfc_trust::TrustError;
use gfc_trust::cert::{ED25519_KEY_LEN, Ed25519Signer, verify_ed25519};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::LedgerError;

const LEAF_PREFIX: u8 = 0x00;
const NODE_PREFIX: u8 = 0x01;

/// Tanda terima *custody transfer* yang ditandatangani server setelah ingest bundel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustodyReceipt {
    pub relay_device_id: [u8; 16],
    pub batch_digest: [u8; 32],
    pub accepted_count: u32,
    pub rejected_count: u32,
    pub merkle_root: [u8; 32],
    pub server_time: u64,
    pub signature: Vec<u8>,
}

impl CustodyReceipt {
    /// Menerbitkan dan menandatangani tanda terima atas daftar `accepted_ids`.
    ///
    /// # Errors
    /// [`LedgerError::Trust`] jika proses penandatanganan Ed25519 gagal.
    pub fn issue(
        signer: &Ed25519Signer,
        relay_device_id: [u8; 16],
        batch_digest: [u8; 32],
        accepted_ids: &[[u8; ID_LEN]],
        rejected_count: u32,
        server_time: u64,
    ) -> Result<Self, LedgerError> {
        let accepted_count = u32::try_from(accepted_ids.len()).unwrap_or(u32::MAX);
        let merkle_root = compute_merkle_root(accepted_ids);
        let mut receipt = Self {
            relay_device_id,
            batch_digest,
            accepted_count,
            rejected_count,
            merkle_root,
            server_time,
            signature: Vec::new(),
        };
        receipt.signature = signer.sign(&receipt.canonical_bytes())?;
        Ok(receipt)
    }

    /// Encoding kanonik deterministik yang ditutup oleh tanda tangan Ed25519.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(112);
        buf.extend_from_slice(b"GFC/v1/custody-receipt");
        buf.extend_from_slice(&self.relay_device_id);
        buf.extend_from_slice(&self.batch_digest);
        buf.extend_from_slice(&self.accepted_count.to_be_bytes());
        buf.extend_from_slice(&self.rejected_count.to_be_bytes());
        buf.extend_from_slice(&self.merkle_root);
        buf.extend_from_slice(&self.server_time.to_be_bytes());
        buf
    }

    /// Memverifikasi tanda tangan Ed25519 pada tanda terima.
    ///
    /// # Errors
    /// [`TrustError::InvalidSignature`] jika tanda tangan tidak cocok.
    pub fn verify(&self, server_public_key: &[u8; ED25519_KEY_LEN]) -> Result<(), TrustError> {
        verify_ed25519(server_public_key, &self.canonical_bytes(), &self.signature)
    }

    /// Memverifikasi bahwa tanda terima cocok dengan daftar `accepted_ids` lokal
    /// dan tanda tangannya sah.
    ///
    /// # Errors
    /// [`LedgerError::InvalidMerkleProof`] jika akar Merkle tidak cocok, atau
    /// [`LedgerError::Trust`] jika tanda tangan tidak valid.
    pub fn verify_for_ids(
        &self,
        server_public_key: &[u8; ED25519_KEY_LEN],
        expected_batch_digest: &[u8; 32],
        local_accepted_ids: &[[u8; ID_LEN]],
    ) -> Result<(), LedgerError> {
        self.verify(server_public_key)?;
        let expected_count = u32::try_from(local_accepted_ids.len()).unwrap_or(u32::MAX);
        if self.accepted_count != expected_count {
            return Err(LedgerError::InvalidMerkleProof);
        }
        if !bool::from(self.batch_digest.ct_eq(expected_batch_digest)) {
            return Err(LedgerError::InvalidMerkleProof);
        }
        let expected_root = compute_merkle_root(local_accepted_ids);
        if !bool::from(self.merkle_root.ct_eq(&expected_root)) {
            return Err(LedgerError::InvalidMerkleProof);
        }
        Ok(())
    }
}

/// Bukti inklusi satu `observation_id` di dalam `CustodyReceipt::merkle_root`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerkleInclusionProof {
    pub leaf_index: usize,
    pub leaf_count: usize,
    pub siblings: Vec<[u8; 32]>,
}

/// Menghitung akar pohon Merkle SHA-256 dengan domain separation daun/node.
#[must_use]
pub fn compute_merkle_root(observation_ids: &[[u8; ID_LEN]]) -> [u8; 32] {
    if observation_ids.is_empty() {
        return [0u8; 32];
    }
    let mut level: Vec<[u8; 32]> = observation_ids.iter().map(hash_leaf).collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut idx = 0;
        while idx < level.len() {
            let left = level[idx];
            let right = if idx + 1 < level.len() {
                level[idx + 1]
            } else {
                left
            };
            next.push(hash_node(&left, &right));
            idx += 2;
        }
        level = next;
    }
    level[0]
}

/// Membangun bukti inklusi Merkle untuk `observation_ids[leaf_index]`.
///
/// # Errors
/// [`LedgerError::MerkleIndexOutOfBounds`] jika `leaf_index >= observation_ids.len()`.
pub fn build_inclusion_proof(
    observation_ids: &[[u8; ID_LEN]],
    leaf_index: usize,
) -> Result<MerkleInclusionProof, LedgerError> {
    let leaf_count = observation_ids.len();
    if leaf_index >= leaf_count {
        return Err(LedgerError::MerkleIndexOutOfBounds {
            index: leaf_index,
            leaf_count,
        });
    }
    let mut level: Vec<[u8; 32]> = observation_ids.iter().map(hash_leaf).collect();
    let mut siblings = Vec::new();
    let mut pos = leaf_index;

    while level.len() > 1 {
        let sibling_idx = if pos.is_multiple_of(2) {
            if pos + 1 < level.len() { pos + 1 } else { pos }
        } else {
            pos - 1
        };
        siblings.push(level[sibling_idx]);

        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut idx = 0;
        while idx < level.len() {
            let left = level[idx];
            let right = if idx + 1 < level.len() {
                level[idx + 1]
            } else {
                left
            };
            next.push(hash_node(&left, &right));
            idx += 2;
        }
        level = next;
        pos /= 2;
    }

    Ok(MerkleInclusionProof {
        leaf_index,
        leaf_count,
        siblings,
    })
}

/// Memverifikasi bukti inklusi `observation_id` terhadap `expected_root`.
///
/// # Errors
/// [`LedgerError::InvalidMerkleProof`] jika jalur hash tidak menghasilkan `expected_root`.
pub fn verify_inclusion_proof(
    observation_id: &[u8; ID_LEN],
    proof: &MerkleInclusionProof,
    expected_root: &[u8; 32],
) -> Result<(), LedgerError> {
    if proof.leaf_count == 0 || proof.leaf_index >= proof.leaf_count {
        return Err(LedgerError::InvalidMerkleProof);
    }
    let mut acc = hash_leaf(observation_id);
    let mut pos = proof.leaf_index;
    let mut width = proof.leaf_count;

    for sibling in &proof.siblings {
        if width <= 1 {
            return Err(LedgerError::InvalidMerkleProof);
        }
        acc = if pos.is_multiple_of(2) {
            hash_node(&acc, sibling)
        } else {
            hash_node(sibling, &acc)
        };
        pos /= 2;
        width = width.div_ceil(2);
    }

    if width != 1 || !bool::from(acc.ct_eq(expected_root)) {
        return Err(LedgerError::InvalidMerkleProof);
    }
    Ok(())
}

fn hash_leaf(id: &[u8; ID_LEN]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update([LEAF_PREFIX]);
    h.update(id);
    let out = h.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(out.as_ref());
    digest
}

fn hash_node(left: &[u8; 32], right: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update([NODE_PREFIX]);
    h.update(left);
    h.update(right);
    let out = h.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(out.as_ref());
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merkle_proofs_verify_for_odd_and_even_batches() {
        let signer = Ed25519Signer::from_seed([0x66; 32]).unwrap();
        let ids: Vec<[u8; ID_LEN]> = (0u8..5).map(|i| [i + 1; ID_LEN]).collect();
        let batch_digest = [0x99; 32];

        let receipt =
            CustodyReceipt::issue(&signer, [0xAA; 16], batch_digest, &ids, 1, 1_796_861_000)
                .unwrap();
        assert!(
            receipt
                .verify_for_ids(&signer.public_key(), &batch_digest, &ids)
                .is_ok()
        );

        for (idx, id) in ids.iter().enumerate() {
            let proof = build_inclusion_proof(&ids, idx).unwrap();
            assert!(verify_inclusion_proof(id, &proof, &receipt.merkle_root).is_ok());
            let mut wrong_id = *id;
            wrong_id[0] ^= 0xFF;
            assert!(verify_inclusion_proof(&wrong_id, &proof, &receipt.merkle_root).is_err());
        }
    }
}
