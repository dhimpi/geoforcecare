//! Non-responder list and SAR priority for the Posko page.
//!
//! A deterministic rule over what the ledger already holds (`presence_current`
//! status bits and last sighting) and the time of the latest active signed
//! alert. It is not a model and makes no prediction about people or the
//! volcano; `DetectResponses` in the ML service remains the full path.
//!
//! Rules (per trip):
//! - candidate when `sos || off_trail || !moving || last_seen < alert_at`;
//!   a moving trip with neither SOS nor off-trail that was seen after the
//!   alert is left out;
//! - P1: `sos || off_trail`;
//! - P2: not P1, and either not seen since the alert or not seen for more than
//!   30 minutes;
//! - P3: the rest (not moving, but seen after the alert within 30 minutes).
//!
//! Every reason in the output comes from a flag or a timestamp; nothing else.

use serde::Serialize;

use crate::repositories::observations::ResponderRow;

/// Status bits as written by ingest into `presence_current.flags`.
const SOS_BIT: i16 = 1 << 6;
const MOVING_BIT: i16 = 1 << 5;
const OFF_TRAIL_BIT: i16 = 1 << 4;

/// A trip not seen for longer than this is P2 even without an alert.
pub const SILENCE_SECS: u64 = 30 * 60;

/// Highest battery level the beacon can carry (3 bits).
const MAX_BATTERY_LEVEL: i16 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Priority {
    P1,
    P2,
    P3,
}

/// One entry of the Posko SAR list, in the props shape the page reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Responder {
    pub trip_id_hex: String,
    pub priority: Priority,
    pub reason: String,
    pub last_seen: i64,
    pub battery_level: Option<i16>,
    pub sos: bool,
    pub off_trail: bool,
    pub moving: bool,
}

/// Builds the sorted non-responder list: P1, then P2, then P3; within one
/// priority the trip seen longest ago comes first. `alert_at` is the
/// `gfc_signed_at` of the latest active alert of the same mode, if any.
pub fn non_responders(rows: &[ResponderRow], alert_at: Option<u64>, now: u64) -> Vec<Responder> {
    let mut list: Vec<Responder> = rows.iter().filter_map(|row| classify(row, alert_at, now)).collect();
    list.sort_by(|a, b| {
        a.priority
            .cmp(&b.priority)
            .then(a.last_seen.cmp(&b.last_seen))
            .then_with(|| a.trip_id_hex.cmp(&b.trip_id_hex))
    });
    list
}

fn classify(row: &ResponderRow, alert_at: Option<u64>, now: u64) -> Option<Responder> {
    let flags = row.flags.unwrap_or(0);
    let sos = flags & SOS_BIT != 0;
    let moving = flags & MOVING_BIT != 0;
    let off_trail = flags & OFF_TRAIL_BIT != 0;

    // A negative or missing timestamp counts as "seen at the epoch": oldest.
    let last_seen = u64::try_from(row.last_seen).unwrap_or(0);
    let unseen_since_alert = alert_at.is_some_and(|alert| last_seen < alert);
    let silent = now.saturating_sub(last_seen) > SILENCE_SECS;

    if !(sos || off_trail || !moving || unseen_since_alert) {
        return None;
    }

    let priority = if sos || off_trail {
        Priority::P1
    } else if unseen_since_alert || silent {
        Priority::P2
    } else {
        Priority::P3
    };

    let mut reasons = Vec::new();
    if sos {
        reasons.push("SOS aktif");
    }
    if off_trail {
        reasons.push("Keluar jalur");
    }
    if unseen_since_alert {
        reasons.push("Belum terlihat setelah peringatan");
    }
    if silent {
        reasons.push("Tidak terlihat lebih dari 30 menit");
    }
    if !moving {
        reasons.push("Tidak bergerak");
    }

    Some(Responder {
        trip_id_hex: hex(&row.trip_id),
        priority,
        reason: reasons.join(", "),
        last_seen: row.last_seen,
        battery_level: row
            .battery_level
            .filter(|level| (0..=MAX_BATTERY_LEVEL).contains(level)),
        sos,
        off_trail,
        moving,
    })
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_797_130_000;
    const ALERT: u64 = NOW - 600;

    fn row(id: u8, last_seen: u64, flags: Option<i16>) -> ResponderRow {
        ResponderRow {
            trip_id: vec![id; 16],
            last_seen: i64::try_from(last_seen).unwrap_or(i64::MAX),
            battery_level: Some(5),
            flags,
        }
    }

    #[test]
    fn empty_ledger_gives_an_empty_list() {
        assert!(non_responders(&[], Some(ALERT), NOW).is_empty());
        assert!(non_responders(&[], None, NOW).is_empty());
    }

    #[test]
    fn sos_and_off_trail_are_p1_even_while_moving() {
        let list = non_responders(
            &[
                row(1, NOW - 10, Some(SOS_BIT | MOVING_BIT)),
                row(2, NOW - 20, Some(OFF_TRAIL_BIT | MOVING_BIT)),
            ],
            None,
            NOW,
        );
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|r| r.priority == Priority::P1));
        assert_eq!(list[0].trip_id_hex, "02".repeat(16), "oldest sighting first");
        assert_eq!(list[0].reason, "Keluar jalur");
        assert_eq!(list[1].reason, "SOS aktif");
        assert!(list[1].sos && list[1].moving && !list[1].off_trail);
    }

    #[test]
    fn moving_trip_seen_after_the_alert_is_left_out() {
        let rows = [row(1, ALERT + 60, Some(MOVING_BIT))];
        assert!(non_responders(&rows, Some(ALERT), NOW).is_empty());
        assert!(non_responders(&rows, None, NOW).is_empty());
    }

    #[test]
    fn moving_trip_not_seen_since_the_alert_is_p2() {
        let list = non_responders(&[row(1, ALERT - 1, Some(MOVING_BIT))], Some(ALERT), NOW);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].priority, Priority::P2);
        assert_eq!(list[0].reason, "Belum terlihat setelah peringatan");
    }

    #[test]
    fn still_trip_silent_for_over_30_minutes_is_p2_without_an_alert() {
        let list = non_responders(&[row(1, NOW - SILENCE_SECS - 1, Some(0))], None, NOW);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].priority, Priority::P2);
        assert_eq!(list[0].reason, "Tidak terlihat lebih dari 30 menit, Tidak bergerak");
    }

    #[test]
    fn still_trip_seen_after_the_alert_and_recently_is_p3() {
        let list = non_responders(&[row(1, ALERT + 60, Some(0))], Some(ALERT), NOW);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].priority, Priority::P3);
        assert_eq!(list[0].reason, "Tidak bergerak");
    }

    #[test]
    fn null_flags_mean_not_moving_and_no_sos() {
        let list = non_responders(&[row(1, NOW - 60, None)], None, NOW);
        assert_eq!(list.len(), 1);
        let entry = &list[0];
        assert_eq!(entry.priority, Priority::P3);
        assert!(!entry.sos && !entry.off_trail && !entry.moving);
    }

    #[test]
    fn list_is_sorted_by_priority_then_oldest_sighting() {
        let list = non_responders(
            &[
                row(1, ALERT + 120, Some(0)),            // P3
                row(2, ALERT - 30, Some(MOVING_BIT)),    // P2
                row(3, NOW - 5, Some(SOS_BIT)),          // P1
                row(4, ALERT - 300, Some(MOVING_BIT)),   // P2, older
                row(5, ALERT + 30, Some(OFF_TRAIL_BIT)), // P1, older
            ],
            Some(ALERT),
            NOW,
        );
        let order: Vec<(Priority, String)> = list
            .iter()
            .map(|r| (r.priority, r.trip_id_hex[..2].to_owned()))
            .collect();
        assert_eq!(
            order,
            vec![
                (Priority::P1, "05".to_owned()),
                (Priority::P1, "03".to_owned()),
                (Priority::P2, "04".to_owned()),
                (Priority::P2, "02".to_owned()),
                (Priority::P3, "01".to_owned()),
            ]
        );
    }

    #[test]
    fn trip_id_is_32_hex_chars_and_out_of_range_battery_is_null() {
        let mut odd = row(0xab, NOW - 60, Some(SOS_BIT));
        odd.battery_level = Some(9);
        let list = non_responders(&[odd], None, NOW);
        assert_eq!(list[0].trip_id_hex, "ab".repeat(16));
        assert_eq!(list[0].trip_id_hex.len(), 32);
        assert_eq!(list[0].battery_level, None);
    }

    #[test]
    fn serializes_to_the_page_contract() {
        let list = non_responders(&[row(1, NOW - 60, Some(SOS_BIT))], None, NOW);
        let value = serde_json::to_value(&list[0]).unwrap_or_default();
        assert_eq!(value["priority"], "P1");
        assert_eq!(value["battery_level"], 5);
        assert_eq!(value["last_seen"], NOW - 60);
        for key in ["trip_id_hex", "reason", "sos", "off_trail", "moving"] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
    }
}
