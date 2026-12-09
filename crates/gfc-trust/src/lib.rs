//! # gfc-trust — akar kepercayaan GFC (CLAUDE.md §6.2)
//!
//! Hierarki kunci, sertifikat perangkat, pencabutan, log transparansi, dan
//! peringatan bertanda tangan. Status: **kerangka** (9 Des); implementasi
//! dasar dijadwalkan Hari 1 (CLAUDE.md §16).
//!
//! Aturan yang wajib dijaga modul-modul di bawah:
//! - Kunci akar Ed25519 dibaca dari file di luar repo (`GFC_ROOT_SIGNING_KEY_PATH`, 0600).
//! - Server tidak menyimpan `K_trip`; selalu diturunkan (`gfc_protocol::derive_trip_key`).
//! - Semua material kunci di memori memakai `zeroize`.

pub mod alert;
pub mod cert;
pub mod revocation;
pub mod transparency;
