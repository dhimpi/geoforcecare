//! # gfc-sim — simulator pendaki SINTETIS & replay Marapi (CLAUDE.md §6.8)
//!
//! Status: **kerangka** (9 Des); implementasi Hari 3. Rencana:
//! - Membangkitkan pendaki sintetis pada graf jalur dari
//!   `scenarios/<nama>/scenario.toml`, mengenkripsi beacon dengan
//!   `gfc-protocol` yang sama dengan ponsel, mensimulasikan perjumpaan BLE,
//!   data mule, dan peringatan.
//! - Mode serangan untuk demo: `--inject-forged`, `--inject-replay`,
//!   `--inject-relay-far`.
//! - Keluaran dikirim ke endpoint ingest **selalu** dengan `mode=SIMULASI`.
//!   Tidak memakai data pribadi korban nyata.

use std::process::ExitCode;

fn main() -> ExitCode {
    eprintln!(
        "gfc-sim belum diimplementasikan (dijadwalkan Hari 3, CLAUDE.md §16). \
         Skenario: scenarios/marapi-2023/scenario.toml (SIMULASI)."
    );
    ExitCode::FAILURE
}
