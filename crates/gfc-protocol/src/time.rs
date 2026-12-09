//! Epoch arithmetic. One epoch = 15 minutes; the pseudonym rotates per epoch.

use core::ops::RangeInclusive;

/// Length of one epoch in seconds (15 minutes).
pub const EPOCH_SECS: u64 = 900;

/// Seconds per "minute" slot inside an epoch.
pub const MINUTE_SECS: u64 = 60;

/// `epoch = floor(unix_secs / 900)`.
#[must_use]
pub const fn epoch_of(unix_secs: u64) -> u64 {
    unix_secs / EPOCH_SECS
}

/// Minute inside the epoch: `floor((unix_secs % 900) / 60)`, always `0..=14`.
#[must_use]
pub const fn minute_of(unix_secs: u64) -> u8 {
    // (unix_secs % 900) / 60 <= 14, so the cast cannot truncate.
    ((unix_secs % EPOCH_SECS) / MINUTE_SECS) as u8
}

/// Start of the minute slot `(epoch, minute)` in Unix seconds (saturating).
#[must_use]
pub const fn beacon_unix_secs(epoch: u64, minute: u8) -> u64 {
    epoch
        .saturating_mul(EPOCH_SECS)
        .saturating_add(minute as u64 * MINUTE_SECS)
}

/// Epochs a verifier should try for a beacon received at `rx_unix_secs`:
/// `epoch(rx) - radius ..= epoch(rx) + radius` (saturating at both ends).
///
/// The server uses `radius = 1` (CLAUDE.md §6.1: "epoch relay ± 1").
#[must_use]
pub const fn epoch_window(rx_unix_secs: u64, radius: u64) -> RangeInclusive<u64> {
    let center = epoch_of(rx_unix_secs);
    center.saturating_sub(radius)..=center.saturating_add(radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_and_minute_boundaries() {
        assert_eq!(epoch_of(0), 0);
        assert_eq!(minute_of(0), 0);
        assert_eq!(epoch_of(899), 0);
        assert_eq!(minute_of(899), 14);
        assert_eq!(epoch_of(900), 1);
        assert_eq!(minute_of(900), 0);
        assert_eq!(minute_of(959), 0);
        assert_eq!(minute_of(960), 1);
        assert_eq!(minute_of(u64::MAX), ((u64::MAX % 900) / 60) as u8);
    }

    #[test]
    fn beacon_time_roundtrip() {
        let t = 1_796_860_812; // arbitrary instant
        let (e, m) = (epoch_of(t), minute_of(t));
        let start = beacon_unix_secs(e, m);
        assert!(start <= t && t < start + MINUTE_SECS);
        assert_eq!(beacon_unix_secs(u64::MAX, 14), u64::MAX);
    }

    #[test]
    fn window_saturates() {
        assert_eq!(epoch_window(0, 1), 0..=1);
        assert_eq!(epoch_window(900 * 10, 1), 9..=11);
        assert_eq!(
            epoch_window(u64::MAX, 1),
            (u64::MAX / 900 - 1)..=(u64::MAX / 900 + 1)
        );
    }
}
