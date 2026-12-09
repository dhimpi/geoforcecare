//! Peringatan bertanda tangan (`SignedAlert`) — Pilar 3 diseminasi.
//!
//! Rencana (CLAUDE.md §6.2):
//! ```text
//! fields: alert_id, mode ("LIVE"|"SIMULASI"), source ("MAGMA Indonesia, PVMBG"),
//!         volcano_code, level_text (VERBATIM), recommendation_text (VERBATIM),
//!         magma_published_at, gfc_fetched_at, gfc_signed_at, ttl_secs, zone_ref
//! signature: Ed25519 atas encoding kanonik
//! ```
//! - `level_text` dan `recommendation_text` disalin **byte-for-byte** dari MAGMA;
//!   tidak boleh diubah satu karakter pun (CLAUDE.md §2.2).
//! - `mode` ikut ditandatangani sehingga peringatan SIMULASI tidak bisa dinaikkan ke LIVE.
//! - `received_at` diisi perangkat penerima dan BUKAN bagian tanda tangan.
//! - Format kanonik (protobuf deterministik vs JSON kanonik) diputuskan lewat ADR.
//!
//! Migrasi dari `backend-rust/src/ews/signed_alert.rs` (file lama kosong).
