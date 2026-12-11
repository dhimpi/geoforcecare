//! Alasan penolakan observasi — dasar penghitung di halaman Audit (CLAUDE.md §6.3).

use serde::{Deserialize, Serialize};

/// Alasan penolakan sebuah observasi. Kode string stabil dipakai sebagai
/// label penghitung dan kolom `observations.reject_reason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RejectReason {
    /// MAC salah (beacon palsu atau rusak).
    BadMac,
    /// Duplikat `(pid, epoch, minute)` atau diputar ulang.
    Replay,
    /// Tidak wajar: relay terlalu jauh dari posisi klaim, kecepatan mustahil.
    Implausible,
    /// Perangkat atau trip sudah dicabut.
    Revoked,
    /// Di luar jendela epoch yang diterima.
    OutOfWindow,
}

impl RejectReason {
    /// Semua alasan, urutan tampilan di halaman Audit.
    pub const ALL: [Self; 5] = [
        Self::BadMac,
        Self::Replay,
        Self::Implausible,
        Self::Revoked,
        Self::OutOfWindow,
    ];

    /// Kode stabil snake_case.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::BadMac => "bad_mac",
            Self::Replay => "replay",
            Self::Implausible => "implausible",
            Self::Revoked => "revoked",
            Self::OutOfWindow => "out_of_window",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_claude_md() {
        let codes: Vec<_> = RejectReason::ALL.iter().map(|r| r.code()).collect();
        assert_eq!(
            codes,
            [
                "bad_mac",
                "replay",
                "implausible",
                "revoked",
                "out_of_window"
            ]
        );
    }
}
