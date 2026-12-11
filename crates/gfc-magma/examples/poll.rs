//! Runs the poller (ADR-0004 schedule) against the real MAGMA API for a while and
//! prints what it holds: a smoke test for the hub. Reuses the stored token and
//! never logs in; never prints the token or the credentials.
//!
//! ```text
//! cargo run -q -p gfc-magma --example poll -- [seconds, default 70]
//! ```
//!
//! `.env` is read from the current directory (repo root). Requests are spaced
//! at least 3 s apart. Startup costs 4 `/api/v2` requests plus the public feed;
//! every further minute costs 1 (`status-date`) plus the feed. With
//! `MAGMA_CACHE_DIR` set, answers on disk younger than their interval are
//! served without asking MAGMA again.

use std::process::ExitCode;
use std::time::Duration;

use gfc_magma::cap::CapEntryKind;
use gfc_magma::{HubConfig, MagmaClient, MagmaConfig, MagmaEvent, MagmaHub};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("GAGAL: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let secs: u64 = match std::env::args().nth(1) {
        Some(arg) => arg
            .parse()
            .map_err(|_| "pemakaian: poll [detik]".to_owned())?,
        None => 70,
    };
    // dotenvy's error can quote the offending line, so never print it.
    dotenvy::from_path(".env")
        .map_err(|_| "gagal membaca .env (isi tidak ditampilkan)".to_owned())?;
    let cfg = MagmaConfig::from_env()
        .map_err(|e| e.to_string())?
        .with_min_request_interval(Duration::from_secs(3));
    let client = MagmaClient::new(cfg).map_err(|e| e.to_string())?;
    let hub_cfg = HubConfig::from_env().map_err(|e| e.to_string())?;
    let hub = MagmaHub::start(client, hub_cfg).map_err(|e| e.to_string())?;
    let mut events = hub.subscribe();

    println!("mode {} — polling {secs} s …", hub.mode().as_str());
    tokio::time::sleep(Duration::from_secs(secs)).await;

    while let Ok(event) = events.try_recv() {
        match event.event {
            MagmaEvent::StatusChanged(c) => println!(
                "PERUBAHAN STATUS {}: {:?} -> {:?}",
                c.name,
                c.before.map(|s| s.status),
                c.after.map(|s| s.status)
            ),
            MagmaEvent::NewEruptionNotice(n) => println!(
                "LETUSAN BARU {} ({}) rekomendasi sama: {:?}",
                n.uuid,
                n.entry.title.unwrap_or_default(),
                n.recommendation_matches
            ),
            MagmaEvent::NewSpecialReport(p) => println!("LAPORAN KHUSUS BARU: {}", p.title),
            MagmaEvent::BearerHalted { reason } => println!("DIHENTIKAN: {reason}"),
            MagmaEvent::RateLimited {
                scope,
                retry_after_secs,
            } => println!("429 ({scope}): jeda {retry_after_secs} s"),
        }
    }

    if let Some(status) = hub.status_date() {
        for group in &status.data.groups {
            println!("{}: {} gunung", group.status, group.volcanoes.len());
        }
        println!(
            "  sumber: {} | {} | diambil {} | basi: {}",
            status.source, status.disclaimer, status.fetched_at_unix, status.stale
        );
    }
    if let Some(var) = hub.var() {
        let newest = var
            .data
            .iter()
            .filter_map(|v| v.report_date.as_deref())
            .max()
            .unwrap_or("-");
        println!("VAR: {} gunung, laporan terbaru {newest}", var.data.len());
    }
    if let Some(list) = hub.volcano_list() {
        println!("Daftar gunung api: {}", list.data.len());
    }
    if let Some(press) = hub.press_releases()
        && let Some(first) = press.data.items.first()
    {
        println!(
            "Laporan khusus terbaru: {} ({})",
            first.title,
            first.date.as_deref().unwrap_or("-")
        );
    }
    if let Some(feed) = hub.cap_feed() {
        let vens: Vec<_> = feed
            .data
            .entries
            .iter()
            .filter(|e| matches!(e.kind, CapEntryKind::Ven { .. }))
            .collect();
        println!(
            "Feed CAP: {} entri, {} VEN; terbaru: {}",
            feed.data.entries.len(),
            vens.len(),
            vens.first().and_then(|e| e.title.as_deref()).unwrap_or("-")
        );
    }

    let health = hub.health();
    for job in &health.jobs {
        println!(
            "{:<34} ok={} gagal={} {}",
            job.path,
            job.last_ok_unix.is_some(),
            job.consecutive_failures,
            job.last_error.as_deref().unwrap_or("")
        );
    }
    if let Some(reason) = &health.bearer_halted {
        println!("/api/v2 DIHENTIKAN: {reason}");
    }
    println!(
        "cache disk: {} jawaban dimuat saat start",
        health.disk_loaded
    );
    if let Some(err) = &health.disk_error {
        println!("cache disk galat: {err}");
    }
    hub.shutdown().await;
    Ok(())
}
