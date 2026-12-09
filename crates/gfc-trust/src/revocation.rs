//! Daftar pencabutan perangkat & perjalanan.
//!
//! Rencana (CLAUDE.md §6.2): daftar ditandatangani dan bernomor urut monoton,
//! disebarkan lewat `GET /api/v1/sync` dan mesh. Beacon/batch dari perangkat
//! atau trip yang dicabut ditolak ledger dengan alasan `revoked`.
