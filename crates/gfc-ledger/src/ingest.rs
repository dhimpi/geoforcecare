//! Ingest batch observasi relay (`POST /api/v1/bundles`).
//!
//! Rencana (CLAUDE.md §6.1, §6.3), urutan "murah dulu, mahal belakangan":
//! 1. Batas ukuran body (256 KB) dan validasi panjang rekaman (27 byte).
//! 2. Verifikasi tanda tangan ECDSA P-256 perangkat relay atas hash batch.
//! 3. Per rekaman: `pid` → `(trip, epoch)` dari tabel precompute untuk
//!    jendela epoch relay ± 1 (`gfc_protocol::epoch_window`).
//! 4. `gfc_protocol::decode_verify` (MAC constant-time).
//! 5. Tolak duplikat `(pid, epoch, minute)` dan yang tidak wajar (jarak GPS
//!    relay ke posisi klaim > jangkauan BLE; kecepatan mustahil).
//! 6. Tulis ke tabel append-only + perbarui `presence_current`.
//!
//! Unggahan idempoten: ID deterministik (`gfc_protocol::observation_id`).
//!
//! Migrasi dari `backend-rust/src/network/bundle_ingest.rs` (file lama kosong).
