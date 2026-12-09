//! Tanda terima *custody transfer*.
//!
//! Rencana (CLAUDE.md §6.3): server mengembalikan `merkle_root` dari
//! `observation_id` yang diterima + jumlah + `server_time`, ditandatangani
//! Ed25519. Ponsel baru menghapus bundel setelah tanda terima valid.
