//! # gfc-exposure — mesin keterpaparan (CLAUDE.md §6.4)
//!
//! Zona resmi, index spasial R*-tree, cek keterpaparan rute, headcount.
//! Status: **kerangka** (9 Des); implementasi Hari 2 (dependensi `geo`, `rstar`).
//! Tidak bergantung pada `gfc-ledger` (CLAUDE.md §4.1).

pub mod headcount;
pub mod route;
pub mod zone;
