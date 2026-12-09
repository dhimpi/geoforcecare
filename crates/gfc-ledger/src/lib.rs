//! # gfc-ledger — ledger kehadiran (CLAUDE.md §6.3)
//!
//! Ingest bundel relay, verifikasi beacon, dedup, dan tanda terima Merkle.
//! Status: **kerangka** (9 Des); implementasi Hari 2.
//!
//! Format wire rekaman observasi 27 byte dan ID deterministiknya ada di
//! `gfc_protocol::ObservationRecord` / `observation_id`, karena ponsel (lewat
//! `gfc-ffi`) harus menghitung ID yang sama untuk memeriksa tanda terima.

pub mod ingest;
pub mod receipt;
pub mod reject;
