//! # gfc-ffi — jembatan UniFFI ke Android (Kotlin)
//!
//! Android **tidak** mengimplementasikan ulang kriptografi beacon: semua lewat
//! `gfc-protocol` yang sama dengan server (CLAUDE.md §6.7, §8). Binding Kotlin
//! dibangkitkan oleh `just android-lib` (cargo-ndk + uniffi-bindgen).
//!
//! Diekspos: kunci trip (dari `K_trip`), `encode`, `decode_verify`, `pseudonym`,
//! helper epoch, dan encoding rekaman observasi 27 byte + ID-nya.
//! Verifikasi `SignedAlert` menyusul setelah `gfc-trust` selesai (Hari 1–3).
//!
//! ## `unsafe`
//! CLAUDE.md §5 mengizinkan crate ini meng-override `unsafe_code` ke `deny`,
//! tetapi itu tidak diperlukan: crate ini tetap `forbid(unsafe_code)` (lint
//! workspace). Tidak ada `unsafe` tulisan tangan; scaffolding `extern "C"`
//! dibangkitkan makro UniFFI dan tidak memicu lint tersebut (diverifikasi
//! dengan UniFFI 0.33).

uniffi::setup_scaffolding!();

pub mod bindings;

pub use bindings::*;
