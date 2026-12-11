//! # gfc-ledger â€” ledger kehadiran (CLAUDE.md Â§6.3)
//!
//! Ingest bundel relay, verifikasi beacon, deduplikasi idempoten, pembaruan
//! status kehadiran terkini, dan tanda terima *custody transfer* Merkle.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod ingest;
pub mod raw_cache;
pub mod receipt;
pub mod reject;

use gfc_protocol::ProtocolError;
use gfc_trust::TrustError;
use thiserror::Error;

/// Kesalahan tingkat bundel atau kriptografi pada operasi ledger.
#[derive(Debug, Error)]
pub enum LedgerError {
    #[error("ukuran bundel melebihi batas maksimum {max} byte (diterima {actual} byte)")]
    BundleTooLarge { max: usize, actual: usize },

    #[error("panjang payload rekaman bukan kelipatan 27 byte (diterima {actual} byte)")]
    InvalidPayloadLength { actual: usize },

    #[error("waktu unggah bundel berada di masa depan terhadap jam server")]
    FutureBatchTimestamp,

    #[error("perangkat relay telah dicabut")]
    RelayRevoked,

    #[error("verifikasi kepercayaan gagal: {0}")]
    Trust(#[from] TrustError),

    #[error("kesalahan protokol: {0}")]
    Protocol(#[from] ProtocolError),

    #[error("indeks daun Merkle {index} di luar jumlah daun {leaf_count}")]
    MerkleIndexOutOfBounds { index: usize, leaf_count: usize },

    #[error("bukti inklusi Merkle tidak valid")]
    InvalidMerkleProof,
}
