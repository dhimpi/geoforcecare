//! Headcount seketika per zona — Pilar 4 kesiapan respons.
//!
//! Rencana (CLAUDE.md §6.4): `headcount(zone, mode)` dari `presence_current`,
//! dan `exposed_set(zone, posterior)` → ekspektasi jumlah orang terpapar +
//! interval, memakai posterior posisi dari layanan ML (`ml/position`).
//! Query LIVE tidak pernah membaca baris SIMULASI (dan sebaliknya).
//!
//! Migrasi dari `backend-rust/src/ews/response_readiness.rs` (file lama
//! kosong); analitik respons (siapa bergerak/diam) ada di `ml/src/gfc_ml/response/`.
