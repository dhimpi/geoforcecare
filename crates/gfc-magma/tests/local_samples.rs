//! Checks the parsers against real MAGMA responses saved locally under
//! `data/cache/` (gitignored; real responses are never committed). Run it
//! explicitly from the repository root:
//!
//! ```text
//! GFC_MAGMA_SAMPLES=data/cache/magma-samples-2026-12-11 \
//!   cargo test -p gfc-magma --test local_samples -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};

use gfc_magma::cap::{CapEntryKind, parse_alert, parse_feed};
use gfc_magma::models::{
    StatusDate, parse_press_releases, parse_var, parse_ven_detail, parse_volcano_list,
};

fn samples_dir() -> PathBuf {
    let Some(dir) = std::env::var_os("GFC_MAGMA_SAMPLES").map(PathBuf::from) else {
        panic!("set GFC_MAGMA_SAMPLES to a folder of saved MAGMA responses");
    };
    if dir.is_absolute() {
        dir
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(dir)
    }
}

/// The first file in `dir` whose name ends with `suffix`.
fn read(dir: &Path, suffix: &str) -> Vec<u8> {
    let entry = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(Result::ok)
        .find(|e| e.file_name().to_string_lossy().ends_with(suffix))
        .unwrap_or_else(|| panic!("no *{suffix} in {}", dir.display()));
    std::fs::read(entry.path()).unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()))
}

#[test]
#[ignore = "needs real MAGMA responses saved locally (GFC_MAGMA_SAMPLES)"]
fn parsers_read_real_responses() {
    let dir = samples_dir();

    let status = StatusDate::parse(&read(&dir, "status_date.json")).unwrap();
    let by_name = status.by_name();
    let list = parse_volcano_list(&read(&dir, "v2_volcano_list.json")).unwrap();
    let var = parse_var(&read(&dir, "v2_volcano_var.json")).unwrap();
    let press = parse_press_releases(&read(&dir, "v2_press_release.json")).unwrap();
    let feed = parse_feed(&read(&dir, "public_cap_feed.xml")).unwrap();

    // ADR-0004: every name in volcano/list appears in status-date with the same level.
    assert_eq!(by_name.len(), list.len());
    for volcano in &list {
        let entry = by_name
            .get(&volcano.name)
            .unwrap_or_else(|| panic!("{} missing from status-date", volcano.name));
        assert_eq!(Some(entry.level), volcano.level, "{}", volcano.name);
        assert!(volcano.latitude.is_some() && volcano.longitude.is_some());
    }
    assert_eq!(var.len(), list.len());
    assert!(var.iter().all(|v| v.recommendation.is_some()));
    assert!(!press.items.is_empty());
    let vens = feed
        .entries
        .iter()
        .filter(|e| matches!(e.kind, CapEntryKind::Ven { .. }))
        .count();
    assert!(vens > 0, "no VEN entry in the feed sample");

    // One eruption, fetched both ways: CAP and the VEN detail must agree.
    let ven_dir = dir.join("ven");
    let alert = parse_alert(&read(&ven_dir, ".xml")).unwrap();
    let detail_suffix = format!("{}.json", alert.identifier.replace('-', "_"));
    let detail = parse_ven_detail(&read(&ven_dir, &detail_suffix)).unwrap();
    assert_eq!(detail.id, alert.identifier);
    assert_eq!(detail.recommendation, alert.instruction);
    assert_eq!(detail.activity_level, alert.alert_level);
    let polygons: usize = alert.areas.iter().map(|a| a.polygons.len()).sum();
    let invalid: usize = alert.areas.iter().map(|a| a.invalid_polygons).sum();
    assert_eq!(invalid, 0);

    println!(
        "status-date {} gunung, volcano/list {}, var {}, laporan khusus {} (total {:?}), \
         feed {} entri ({vens} VEN), CAP {} polygon",
        by_name.len(),
        list.len(),
        var.len(),
        press.items.len(),
        press.total,
        feed.entries.len(),
        polygons
    );
}
