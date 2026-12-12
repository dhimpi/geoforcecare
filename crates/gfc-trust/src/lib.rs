//! # gfc-trust — akar kepercayaan GFC (CLAUDE.md §6.2)
//!
//! Hierarki kunci Ed25519 (akar & wilayah), sertifikat perangkat ECDSA P-256,
//! daftar pencabutan monoton, log transparansi berantai hash, dan peringatan
//! resmi bertanda tangan (`SignedAlert`).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod alert;
pub mod cert;
pub mod revocation;
pub mod transparency;

use sha2::{Digest, Sha256};
use thiserror::Error;

/// Kesalahan operasi kriptografi dan verifikasi kepercayaan GFC.
#[derive(Debug, Error)]
pub enum TrustError {
    #[error("gagal membaca berkas kunci: {0}")]
    KeyIo(#[from] std::io::Error),

    #[error("panjang atau format material kunci tidak valid: {0}")]
    InvalidKeyMaterial(&'static str),

    #[error("tanda tangan kriptografis tidak valid")]
    InvalidSignature,

    #[error("sertifikat atau peringatan sudah kedaluwarsa")]
    Expired,

    #[error("sertifikat atau peringatan belum berlaku")]
    NotYetValid,

    #[error("mode tidak sesuai (expected {expected}, got {actual})")]
    ModeMismatch {
        expected: &'static str,
        actual: &'static str,
    },

    #[error("ID wilayah pada sertifikat tidak cocok")]
    RegionMismatch,

    #[error("nomor urut revokasi mundur atau duplikat (current={current}, incoming={incoming})")]
    StaleRevocationSequence { current: u64, incoming: u64 },

    #[error("integritas rantai transparency log rusak pada indeks {index}")]
    BrokenTransparencyChain { index: u64 },

    #[error("teks level atau rekomendasi MAGMA kosong")]
    EmptyAlertText,

    #[error("kode gunung tidak valid (harus 3 byte ASCII huruf besar/angka)")]
    InvalidVolcanoCode,
}

/// Menghitung SHA-256 32-byte secara deterministik.
#[must_use]
pub(crate) fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(data);
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

/// Menulis byte slice dengan panjang 32-bit big-endian untuk canonical encoding.
pub(crate) fn put_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(bytes);
}

/// Menulis string UTF-8 secara verbatim (byte-for-byte) dengan prefix panjang.
pub(crate) fn put_str_verbatim(buf: &mut Vec<u8>, s: &str) {
    put_len_prefixed(buf, s.as_bytes());
}
