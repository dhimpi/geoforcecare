//! Change detection between polls (ADR-0004, Konsekuensi): level changes in
//! `status-date`, new CAP entries and new special reports. The first snapshot
//! after start only sets the baseline and reports nothing.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

use serde::Serialize;

use crate::models::{StatusDate, VolcanoStatus};

/// A volcano whose level, level text or effective date changed, or that
/// entered or left the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusChange {
    /// Name as in `status-date`.
    pub name: String,
    /// Previous entry; `None` when the volcano is new in the list.
    pub before: Option<VolcanoStatus>,
    /// Current entry; `None` when the volcano left the list.
    pub after: Option<VolcanoStatus>,
}

/// Remembers the previous `status-date` snapshot.
#[derive(Debug, Default)]
pub struct StatusTracker {
    last: Option<BTreeMap<String, VolcanoStatus>>,
}

impl StatusTracker {
    /// A tracker without a baseline.
    pub fn new() -> Self {
        Self::default()
    }

    /// Changes since the previous snapshot. The first snapshot sets the baseline.
    pub fn observe(&mut self, snapshot: &StatusDate) -> Vec<StatusChange> {
        let current = snapshot.by_name();
        let changes = match &self.last {
            Some(last) => diff_status(last, &current),
            None => Vec::new(),
        };
        self.last = Some(current);
        changes
    }
}

/// Differences between two snapshots, ordered by name.
pub fn diff_status(
    before: &BTreeMap<String, VolcanoStatus>,
    after: &BTreeMap<String, VolcanoStatus>,
) -> Vec<StatusChange> {
    let names: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    names
        .into_iter()
        .filter_map(|name| {
            let (b, a) = (before.get(name), after.get(name));
            (b != a).then(|| StatusChange {
                name: name.clone(),
                before: b.cloned(),
                after: a.cloned(),
            })
        })
        .collect()
}

/// Reports IDs not seen before. It remembers the last `capacity` IDs, so an
/// entry that drops out of a feed and comes back within that window does not
/// fire twice.
#[derive(Debug)]
pub struct NewItemDetector {
    seen: HashSet<String>,
    order: VecDeque<String>,
    capacity: usize,
    primed: bool,
}

impl NewItemDetector {
    /// A detector remembering up to `capacity` IDs (at least 1).
    pub fn new(capacity: usize) -> Self {
        Self {
            seen: HashSet::new(),
            order: VecDeque::new(),
            capacity: capacity.max(1),
            primed: false,
        }
    }

    /// IDs not seen before, in input order. The first call only primes.
    pub fn observe<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut new = Vec::new();
        for id in ids {
            if !self.seen.insert(id.to_owned()) {
                continue;
            }
            self.order.push_back(id.to_owned());
            if self.order.len() > self.capacity
                && let Some(oldest) = self.order.pop_front()
            {
                self.seen.remove(&oldest);
            }
            if self.primed {
                new.push(id.to_owned());
            }
        }
        self.primed = true;
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdata;

    fn snapshot(entries: &[(&str, i64, &str)]) -> StatusDate {
        StatusDate::parse(testdata::status_date(entries).as_bytes()).unwrap()
    }

    fn status(level: i64, date: &str) -> VolcanoStatus {
        VolcanoStatus {
            level,
            status: testdata::level_text(level).into(),
            date: Some(date.into()),
        }
    }

    #[test]
    fn first_snapshot_is_only_a_baseline() {
        let mut t = StatusTracker::new();
        assert!(t.observe(&snapshot(&[("A", 1, "2026-01-01")])).is_empty());
        assert!(t.observe(&snapshot(&[("A", 1, "2026-01-01")])).is_empty());
    }

    #[test]
    fn level_change_reports_before_and_after() {
        let mut t = StatusTracker::new();
        t.observe(&snapshot(&[("A", 1, "2026-01-01"), ("B", 2, "2026-01-02")]));
        let changes = t.observe(&snapshot(&[("A", 3, "2026-03-01"), ("B", 2, "2026-01-02")]));
        assert_eq!(
            changes,
            [StatusChange {
                name: "A".into(),
                before: Some(status(1, "2026-01-01")),
                after: Some(status(3, "2026-03-01")),
            }]
        );
    }

    #[test]
    fn new_effective_date_at_the_same_level_is_a_change() {
        let mut t = StatusTracker::new();
        t.observe(&snapshot(&[("A", 2, "2026-01-01")]));
        let changes = t.observe(&snapshot(&[("A", 2, "2026-06-01")]));
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].after, Some(status(2, "2026-06-01")));
    }

    #[test]
    fn volcanoes_entering_or_leaving_the_list_are_reported() {
        let before = snapshot(&[("A", 1, "2026-01-01"), ("B", 1, "2026-01-01")]).by_name();
        let after = snapshot(&[("B", 1, "2026-01-01"), ("C", 2, "2026-01-05")]).by_name();
        let changes = diff_status(&before, &after);
        let names: Vec<(&str, bool, bool)> = changes
            .iter()
            .map(|c| (c.name.as_str(), c.before.is_some(), c.after.is_some()))
            .collect();
        assert_eq!(names, [("A", true, false), ("C", false, true)]);
    }

    #[test]
    fn new_items_fire_once_after_priming() {
        let mut d = NewItemDetector::new(10);
        assert!(d.observe(["a", "b"]).is_empty());
        assert_eq!(d.observe(["c", "a", "b"]), ["c"]);
        assert!(d.observe(["c", "a", "b"]).is_empty());
    }

    #[test]
    fn an_empty_first_snapshot_still_primes() {
        let mut d = NewItemDetector::new(10);
        assert!(d.observe(std::iter::empty()).is_empty());
        assert_eq!(d.observe(["a"]), ["a"]);
    }

    #[test]
    fn detector_memory_is_bounded() {
        let mut d = NewItemDetector::new(2);
        d.observe(["a"]);
        assert_eq!(d.observe(["b", "c"]), ["b", "c"]);
        assert!(d.seen.len() <= 2 && d.order.len() <= 2);
        assert_eq!(d.observe(["a"]), ["a"], "evicted IDs are forgotten");
    }
}
