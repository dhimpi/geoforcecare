//! Attribution wrapper for every value leaving the adapter (CLAUDE.md §2.2, §6.5).
//!
//! Every value carries its mode (LIVE or SIMULASI), its source, the disclaimer,
//! the publication time exactly as MAGMA wrote it, the time GFC received it, and
//! a staleness flag. One wrapper never mixes LIVE and SIMULASI data (§10.2).

use serde::{Deserialize, Serialize};

use crate::{DISCLAIMER, SOURCE_ATTRIBUTION, STALE_LABEL};

/// Source label for synthetic data; it never names MAGMA as the source.
pub const SIMULATION_SOURCE: &str = "SIMULASI: data sintetis GFC, bukan dari MAGMA Indonesia";

/// Where a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DataMode {
    /// Real MAGMA data, shown as-is.
    #[serde(rename = "LIVE")]
    Live,
    /// Synthetic data for demos and replays, always watermarked.
    #[serde(rename = "SIMULASI")]
    Simulasi,
}

impl DataMode {
    /// `"LIVE"` or `"SIMULASI"`, as stored in the `mode` columns.
    pub const fn as_str(self) -> &'static str {
        match self {
            DataMode::Live => "LIVE",
            DataMode::Simulasi => "SIMULASI",
        }
    }

    /// Source label shown next to the data.
    pub const fn source(self) -> &'static str {
        match self {
            DataMode::Live => SOURCE_ATTRIBUTION,
            DataMode::Simulasi => SIMULATION_SOURCE,
        }
    }
}

/// A value with its mandatory attribution.
#[derive(Debug, Clone, Serialize)]
pub struct Attributed<T> {
    /// The value itself; texts inside are verbatim.
    pub data: T,
    /// LIVE or SIMULASI.
    pub mode: DataMode,
    /// "MAGMA Indonesia, PVMBG" for LIVE, [`SIMULATION_SOURCE`] for SIMULASI.
    pub source: &'static str,
    /// "Bukan kanal peringatan resmi PVMBG".
    pub disclaimer: &'static str,
    /// Publication time exactly as MAGMA wrote it ("waktu terbit"), when the
    /// response has one.
    pub published_at: Option<String>,
    /// When GFC received the response, Unix seconds ("waktu diambil").
    pub fetched_at_unix: u64,
    /// `true` once the copy is older than its staleness limit.
    pub stale: bool,
    /// "mungkin tidak terkini" when `stale`, for clients that only print labels.
    pub stale_label: Option<&'static str>,
}

impl<T> Attributed<T> {
    /// Wraps `data`; `stale` follows from the age at `now_unix`.
    pub fn new(
        data: T,
        mode: DataMode,
        published_at: Option<String>,
        fetched_at_unix: u64,
        now_unix: u64,
        stale_after_secs: u64,
    ) -> Self {
        let stale = is_stale(fetched_at_unix, now_unix, stale_after_secs);
        Self {
            data,
            mode,
            source: mode.source(),
            disclaimer: DISCLAIMER,
            published_at,
            fetched_at_unix,
            stale,
            stale_label: stale.then_some(STALE_LABEL),
        }
    }

    /// Transforms the value and keeps the attribution.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Attributed<U> {
        Attributed {
            data: f(self.data),
            mode: self.mode,
            source: self.source,
            disclaimer: self.disclaimer,
            published_at: self.published_at,
            fetched_at_unix: self.fetched_at_unix,
            stale: self.stale,
            stale_label: self.stale_label,
        }
    }

    /// Replaces the publication time, e.g. with CAP `sent` once the body is parsed.
    pub fn with_published_at(mut self, published_at: Option<String>) -> Self {
        self.published_at = published_at;
        self
    }
}

/// `true` when data fetched at `fetched_at_unix` is at least `stale_after_secs`
/// old at `now_unix`. A fetch time in the future (clock skew) counts as fresh.
pub fn is_stale(fetched_at_unix: u64, now_unix: u64, stale_after_secs: u64) -> bool {
    now_unix.saturating_sub(fetched_at_unix) >= stale_after_secs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_values_name_magma_and_carry_the_disclaimer() {
        let a = Attributed::new(1, DataMode::Live, Some("2026-12-10".into()), 100, 100, 900);
        assert_eq!(a.mode.as_str(), "LIVE");
        assert_eq!(a.source, "MAGMA Indonesia, PVMBG");
        assert_eq!(a.disclaimer, "Bukan kanal peringatan resmi PVMBG");
        assert_eq!(a.published_at.as_deref(), Some("2026-12-10"));
        assert_eq!(a.fetched_at_unix, 100);
    }

    #[test]
    fn simulation_values_never_name_magma_as_source() {
        let a = Attributed::new(1, DataMode::Simulasi, None, 100, 100, 900);
        assert_eq!(a.mode.as_str(), "SIMULASI");
        assert!(a.source.starts_with("SIMULASI"), "{}", a.source);
        assert_ne!(a.source, SOURCE_ATTRIBUTION);
        assert_eq!(a.disclaimer, DISCLAIMER);
    }

    #[test]
    fn values_turn_stale_at_the_limit() {
        assert!(!is_stale(1_000, 1_899, 900));
        assert!(is_stale(1_000, 1_900, 900));
        assert!(!is_stale(2_000, 1_000, 900), "clock skew is not staleness");

        let old = Attributed::new((), DataMode::Live, None, 0, 900, 900);
        assert!(old.stale);
        assert_eq!(old.stale_label, Some(STALE_LABEL));
        let fresh = Attributed::new((), DataMode::Live, None, 0, 10, 900);
        assert!(!fresh.stale);
        assert_eq!(fresh.stale_label, None);
    }

    #[test]
    fn map_and_publication_time_keep_the_attribution() {
        let a = Attributed::new(2, DataMode::Live, None, 5, 5, 900)
            .map(|n| n * 10)
            .with_published_at(Some("2026-12-11T23:40:00+09:00".into()));
        assert_eq!(a.data, 20);
        assert_eq!(a.source, SOURCE_ATTRIBUTION);
        assert_eq!(a.fetched_at_unix, 5);
        assert_eq!(a.published_at.as_deref(), Some("2026-12-11T23:40:00+09:00"));
    }

    #[test]
    fn serialises_the_mode_as_its_label() {
        let json =
            serde_json::to_value(Attributed::new(7, DataMode::Simulasi, None, 1, 1, 900)).unwrap();
        assert_eq!(json["mode"], "SIMULASI");
        assert_eq!(json["data"], 7);
        assert_eq!(json["disclaimer"], DISCLAIMER);
    }
}
