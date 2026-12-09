//! Log transparansi append-only berantai hash.
//!
//! Rencana (CLAUDE.md §6.2):
//! `entry_hash = SHA-256(prev_hash ‖ canonical(entry))`, signed tree head
//! berkala. Setiap penerbitan/pencabutan kunci dan setiap peringatan yang
//! ditandatangani masuk log. Fungsi verifikasi rantai dipakai halaman Audit
//! (juga diverifikasi ulang di browser).
