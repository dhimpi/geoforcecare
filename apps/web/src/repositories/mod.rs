//! PostgreSQL-backed persistence for the GFC trust/ledger/web flow.
//!
//! Handlers stay thin: they validate and verify with `gfc-*` crates, then call
//! these functions. LIVE and SIMULASI rows never mix because every query takes
//! an explicit mode.

use gfc_exposure::OperationalMode;

pub mod alerts;
pub mod audits;
pub mod devices;
pub mod observations;
pub mod transparency;
pub mod trips;
pub mod zones;

pub(crate) fn mode_str(mode: OperationalMode) -> &'static str {
    match mode {
        OperationalMode::Live => "LIVE",
        OperationalMode::Simulasi => "SIMULASI",
    }
}
