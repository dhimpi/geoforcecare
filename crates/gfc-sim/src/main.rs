//! # gfc-sim — simulator pendaki SINTETIS & replay (CLAUDE.md §6.8)
//!
//! Membangkitkan jejak pendaki sintetis dan observasi relay BLE berlabel
//! `SIMULASI`, mengenkripsi beacon dengan `gfc-protocol`, serta mendukung
//! injeksi skenario anomali (`--inject-forged`, `--inject-replay`,
//! `--inject-relay-far`) untuk pengujian dan demo.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use gfc_exposure::zone::{OfficialZone, ZoneGeometry};
use gfc_exposure::{LatLon, OperationalMode};
use gfc_ledger::ingest::{
    BundleUpload, GeoPointE7, PresenceLedger, TrailLocator, TripIndex, compute_bundle_digest,
};
use gfc_ledger::reject::RejectReason;
use gfc_protocol::{
    BeaconFields, BeaconKeys, ID_LEN, OBSERVATION_RECORD_LEN, ObservationRecord, derive_device_key,
    derive_trip_keys, encode, epoch_of, minute_of, observation_id,
};
use gfc_trust::cert::{Ed25519Signer, P256TestSigner, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use serde::{Deserialize, Serialize};

/// Upper bound on synthetic hikers per run (device and trip IDs carry the index in one byte).
pub const MAX_HIKERS: usize = 200;
/// Upper bound on time steps per run.
pub const MAX_STEPS: usize = 30;

/// Marapi (MAR) reference point from MAGMA Indonesia, PVMBG: `GET /api/v2/volcano/list`,
/// fields `ga_lat_gapi`/`ga_lon_gapi`, fetched 2026-12-10. Centre of the synthetic zone when a
/// scenario does not set `[mountain] crater_lat`/`crater_lon`.
pub const MARAPI_CRATER_MAGMA: (f64, f64) = (-0.381, 100.473);

/// Synthetic zone radius when a scenario does not set `[zone] radius_km` (CLAUDE.md §10.3).
pub const DEFAULT_ZONE_RADIUS_KM: f64 = 3.0;

/// Konfigurasi simulasi yang dieksekusi (`mode` selalu `SIMULASI`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SimulationConfig {
    pub mode: String,
    pub scenario_name: String,
    pub volcano_code: String,
    pub start_unix: u64,
    pub step_secs: u64,
    pub steps: usize,
    pub hikers: usize,
    /// Centre of the synthetic zone (decimal degrees, WGS84).
    pub crater_lat: f64,
    pub crater_lon: f64,
    /// Radius of the SYNTHETIC zone around the crater, in km; never an official zone.
    pub zone_radius_km: f64,
    pub inject_forged: bool,
    pub inject_replay: bool,
    pub inject_relay_far: bool,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            mode: "SIMULASI".to_owned(),
            scenario_name: "marapi-2023-synthetic".to_owned(),
            volcano_code: "MAR".to_owned(),
            start_unix: 1_796_860_800,
            step_secs: 60,
            steps: 4,
            hikers: 3,
            crater_lat: MARAPI_CRATER_MAGMA.0,
            crater_lon: MARAPI_CRATER_MAGMA.1,
            zone_radius_km: DEFAULT_ZONE_RADIUS_KM,
            inject_forged: false,
            inject_replay: false,
            inject_relay_far: false,
        }
    }
}

/// Hasil satu putaran simulasi sintetis beserta metrik ingest ledger.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationReport {
    pub mode: String,
    pub scenario_name: String,
    pub generated_records: usize,
    pub accepted_count: usize,
    pub rejected_count: usize,
    pub bad_mac_rejects: u64,
    pub replay_rejects: u64,
    pub implausible_rejects: u64,
    pub receipt_merkle_root_hex: String,
    pub hikers: usize,
    pub zone_radius_km: f64,
    /// People (trips) whose latest accepted position lies inside the synthetic zone.
    pub simulasi_headcount: usize,
    /// Hiker number (1-based) hit by each attack, `None` when the attack is off.
    pub forged_hiker: Option<usize>,
    pub replay_hiker: Option<usize>,
    pub relay_far_hiker: Option<usize>,
}

#[derive(Debug, Clone)]
struct CliArgs {
    scenario_path: Option<PathBuf>,
    /// `--hikers`/`--steps` override the scenario only when given.
    hikers: Option<usize>,
    steps: Option<usize>,
    inject_forged: bool,
    inject_replay: bool,
    inject_relay_far: bool,
    json_output: bool,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<CliArgs, String> {
    let mut cli = CliArgs {
        scenario_path: None,
        hikers: None,
        steps: None,
        inject_forged: false,
        inject_replay: false,
        inject_relay_far: false,
        json_output: false,
    };

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--scenario" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--scenario memerlukan path berkas".to_owned())?;
                cli.scenario_path = Some(PathBuf::from(val));
            }
            "--hikers" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--hikers memerlukan angka bulat".to_owned())?;
                cli.hikers = Some(
                    val.parse::<usize>()
                        .map_err(|_| format!("nilai --hikers tidak valid: {val}"))?
                        .clamp(1, MAX_HIKERS),
                );
            }
            "--steps" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--steps memerlukan angka bulat".to_owned())?;
                cli.steps = Some(
                    val.parse::<usize>()
                        .map_err(|_| format!("nilai --steps tidak valid: {val}"))?
                        .clamp(1, MAX_STEPS),
                );
            }
            "--inject-forged" => cli.inject_forged = true,
            "--inject-replay" => cli.inject_replay = true,
            "--inject-relay-far" => cli.inject_relay_far = true,
            "--json" => cli.json_output = true,
            other => {
                return Err(format!("argumen tidak dikenali: {other}"));
            }
        }
    }
    Ok(cli)
}

fn load_scenario_config(cli: &CliArgs) -> Result<SimulationConfig, String> {
    let mut cfg = SimulationConfig::default();
    if let Some(path) = &cli.scenario_path {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("gagal membaca skenario {}: {e}", path.display()))?;
        apply_scenario(&raw, &mut cfg)?;
    }

    cfg.mode = "SIMULASI".to_owned();
    if let Some(hikers) = cli.hikers {
        cfg.hikers = hikers;
    }
    if let Some(steps) = cli.steps {
        cfg.steps = steps;
    }
    cfg.inject_forged = cli.inject_forged;
    cfg.inject_replay = cli.inject_replay;
    cfg.inject_relay_far = cli.inject_relay_far;
    Ok(cfg)
}

/// Applies the keys the simulator uses from a `scenario.toml` (flat `key = value` lines under
/// `[section]` headers). Unknown keys are ignored; a known key with an invalid value is an
/// error rather than a silent default, so a typo cannot change the scenario unnoticed.
fn apply_scenario(raw: &str, cfg: &mut SimulationConfig) -> Result<(), String> {
    let mut section = String::new();
    let mut crater_lat = None;
    let mut crater_lon = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(name) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = name.trim().to_owned();
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = scalar_value(v);
        match (section.as_str(), key) {
            (_, "name" | "scenario_name") => cfg.scenario_name = val.to_owned(),
            (_, "volcano_code") => cfg.volcano_code = val.to_owned(),
            (_, "start_unix") => cfg.start_unix = parse_value(key, val)?,
            (_, "step_secs") => cfg.step_secs = parse_value::<u64>(key, val)?.max(1),
            (_, "steps") => cfg.steps = parse_value::<usize>(key, val)?.clamp(1, MAX_STEPS),
            (_, "hikers") | ("hikers", "count") => {
                cfg.hikers = parse_value::<usize>(key, val)?.clamp(1, MAX_HIKERS);
            }
            ("mountain", "crater_lat") => crater_lat = Some(parse_value::<f64>(key, val)?),
            ("mountain", "crater_lon") => crater_lon = Some(parse_value::<f64>(key, val)?),
            ("zone", "kind") if val != "radius" => {
                return Err(format!(
                    "zona sintetis hanya mendukung kind = \"radius\", bukan \"{val}\""
                ));
            }
            ("zone", "radius_km") => {
                cfg.zone_radius_km = checked_radius_km(parse_value(key, val)?)?;
            }
            _ => {}
        }
    }
    match (crater_lat, crater_lon) {
        (Some(lat), Some(lon)) => {
            LatLon::new(lat, lon).map_err(|e| format!("titik kawah skenario tidak valid: {e}"))?;
            cfg.crater_lat = lat;
            cfg.crater_lon = lon;
        }
        (None, None) => {}
        _ => return Err("crater_lat dan crater_lon harus diisi bersama".to_owned()),
    }
    Ok(())
}

/// The value of a `key = value` line: a quoted string up to its closing quote, otherwise the
/// text before an inline `#` comment.
fn scalar_value(raw: &str) -> &str {
    let raw = raw.trim();
    match raw.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or(quoted),
        None => raw.split('#').next().unwrap_or(raw).trim(),
    }
}

fn parse_value<T: std::str::FromStr>(key: &str, val: &str) -> Result<T, String> {
    val.parse::<T>()
        .map_err(|_| format!("nilai {key} di skenario tidak valid: {val}"))
}

/// A synthetic zone radius must be positive and finite; the 100 km cap catches unit mistakes
/// (metres typed as km).
fn checked_radius_km(radius_km: f64) -> Result<f64, String> {
    if radius_km.is_finite() && radius_km > 0.0 && radius_km <= 100.0 {
        Ok(radius_km)
    } else {
        Err(format!(
            "radius_km zona sintetis harus > 0 dan <= 100, bukan {radius_km}"
        ))
    }
}

/// Where the simulator placed each beacon on its synthetic trail, keyed by
/// `(trip_id, seg_no, offset)`.
///
/// It stands in for the OSM trail graph (CLAUDE.md §10.1), which is not loaded yet, so the
/// ledger can compare a relay's GPS with the trail point the beacon claims. The points are the
/// simulator's own synthetic positions; nothing here comes from a real trail or a real hiker.
#[derive(Debug, Default, Clone)]
pub struct SimTrail {
    points: BTreeMap<([u8; 16], u16, u8), GeoPointE7>,
}

impl SimTrail {
    fn place(&mut self, trip_id: [u8; 16], seg_no: u16, offset: u8, point: GeoPointE7) {
        self.points.insert((trip_id, seg_no, offset), point);
    }
}

impl TrailLocator for SimTrail {
    fn locate(&self, trip_id: &[u8; 16], seg_no: u16, offset: u8) -> Option<GeoPointE7> {
        self.points.get(&(*trip_id, seg_no, offset)).copied()
    }
}

/// Synthetic bundle: raw 27-byte records, the trip index, the expected observation IDs, and
/// the synthetic trail the beacons were placed on.
pub struct SyntheticBundle {
    pub raw_records: Vec<u8>,
    pub trip_index: TripIndex,
    pub expected_ids: Vec<[u8; ID_LEN]>,
    pub trail: SimTrail,
}

/// Hiker index (0-based) hit by each enabled attack at step 0.
///
/// Enabled attacks take hikers 0, 1, 2 in the order forged, replay, relay-far, so every attack
/// lands on its own hiker and reaches the check meant to catch it: a replay or a far relay of a
/// forged beacon would only ever fail its MAC, and a replay of a far-relayed beacon would never
/// be counted as a replay because the original is rejected first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttackTargets {
    pub forged: Option<usize>,
    pub replay: Option<usize>,
    pub relay_far: Option<usize>,
}

impl AttackTargets {
    /// Assigns one distinct hiker per enabled attack, or explains why there are too few.
    pub fn for_config(cfg: &SimulationConfig) -> Result<Self, String> {
        let mut next = 0usize;
        let mut take = |enabled: bool| {
            enabled.then(|| {
                let hiker = next;
                next += 1;
                hiker
            })
        };
        let targets = Self {
            forged: take(cfg.inject_forged),
            replay: take(cfg.inject_replay),
            relay_far: take(cfg.inject_relay_far),
        };
        if next > cfg.hikers {
            return Err(format!(
                "{next} serangan diaktifkan tetapi hanya ada {} pendaki; tiap serangan butuh \
                 pendaki sendiri agar ditolak dengan alasannya sendiri (pakai --hikers {next} atau lebih)",
                cfg.hikers
            ));
        }
        Ok(targets)
    }
}

/// Membangkitkan bundel rekaman 27-byte sintetis beserta indeks trip yang sesuai.
#[must_use]
pub fn build_synthetic_bundle(
    cfg: &SimulationConfig,
    targets: AttackTargets,
    master_key: &[u8; 32],
    relay_device_id: &[u8; 16],
) -> SyntheticBundle {
    let mut trip_index = TripIndex::new();
    let mut raw_records = Vec::new();
    let mut expected_ids = Vec::new();
    let mut trail = SimTrail::default();

    let start_epoch = epoch_of(cfg.start_unix);
    let end_epoch = epoch_of(
        cfg.start_unix
            .saturating_add((cfg.steps as u64).saturating_mul(cfg.step_secs)),
    );

    let mut hiker_keys: Vec<([u8; 16], BeaconKeys)> = Vec::with_capacity(cfg.hikers);
    for h_idx in 0..cfg.hikers {
        let mut dev_id = [0u8; 16];
        dev_id[0] = 0x50;
        dev_id[15] = u8::try_from(h_idx + 1).unwrap_or(255);

        let mut trip_id = [0u8; 16];
        trip_id[0] = 0x90;
        trip_id[15] = u8::try_from(h_idx + 1).unwrap_or(255);

        let k_dev = derive_device_key(master_key, &dev_id);
        let keys = derive_trip_keys(&k_dev, &trip_id);
        trip_index.register_trip_epochs(
            trip_id,
            &keys,
            start_epoch.saturating_sub(1),
            end_epoch + 1,
        );
        hiker_keys.push((trip_id, keys));
    }

    for step in 0..cfg.steps {
        let t_unix = cfg
            .start_unix
            .saturating_add((step as u64).saturating_mul(cfg.step_secs));
        let epoch = epoch_of(t_unix);
        let minute = minute_of(t_unix);

        for (h_idx, (trip_id, keys)) in hiker_keys.iter().enumerate() {
            let seg_no = u16::try_from((step + h_idx * 3) % 64).unwrap_or(0);
            let offset = u8::try_from((step * 11 + h_idx * 7) % 64).unwrap_or(0);
            let battery = u8::try_from(7 - (step % 4)).unwrap_or(5);

            let fields = BeaconFields::new(seg_no, offset, battery, minute)
                .unwrap_or_else(|_| {
                    BeaconFields::new(0, 0, 5, 0).unwrap_or_else(|_| unreachable!())
                })
                .with_moving(true);

            let mut beacon = encode(keys, epoch, &fields);
            if targets.forged == Some(h_idx) && step == 0 {
                // Rusak bit MAC terakhir untuk mensimulasikan beacon palsu/terkorupsi.
                beacon[12] ^= 0xFF;
            }

            let base_lat_e7: i32 =
                -3_850_000 - i32::try_from(step * 400 + h_idx * 600).unwrap_or(0);
            let base_lon_e7: i32 = 1_004_700_000 + i32::try_from(h_idx * 500).unwrap_or(0);
            // The beacon claims this trail point; an honest relay hears it from there.
            trail.place(
                *trip_id,
                seg_no,
                offset,
                GeoPointE7 {
                    lat_e7: base_lat_e7,
                    lon_e7: base_lon_e7,
                },
            );
            let (rx_lat_e7, rx_lon_e7) = if targets.relay_far == Some(h_idx) && step == 0 {
                // A relay reporting this real beacon from ~22 km away: beyond BLE range of the
                // claimed trail point, so the ledger rejects it as Implausible.
                (base_lat_e7.saturating_add(2_000_000), base_lon_e7)
            } else {
                (base_lat_e7, base_lon_e7)
            };

            let rx_time = u32::try_from(t_unix.saturating_add(2)).unwrap_or(u32::MAX);
            let rec = ObservationRecord {
                beacon,
                rx_time,
                rx_lat_e7,
                rx_lon_e7,
                rssi: -74,
                flags: 0,
            };
            expected_ids.push(observation_id(&beacon, relay_device_id, rx_time));
            raw_records.extend_from_slice(&rec.to_bytes());

            if targets.replay == Some(h_idx) && step == 0 {
                // Putar ulang beacon identik pada slot epoch/menit yang sama dengan rx_time berbeda.
                let replay_rx_time = rx_time.saturating_add(3);
                let replay_rec = ObservationRecord {
                    beacon,
                    rx_time: replay_rx_time,
                    rx_lat_e7,
                    rx_lon_e7,
                    rssi: -76,
                    flags: 0,
                };
                expected_ids.push(observation_id(&beacon, relay_device_id, replay_rx_time));
                raw_records.extend_from_slice(&replay_rec.to_bytes());
            }
        }
    }

    SyntheticBundle {
        raw_records,
        trip_index,
        expected_ids,
        trail,
    }
}

/// Menjalankan simulasi penuh ke `PresenceLedger` dan menghitung `headcount` mode `SIMULASI`.
pub fn run_simulation(cfg: &SimulationConfig) -> Result<SimulationReport, String> {
    let targets = AttackTargets::for_config(cfg)?;
    let root = Ed25519Signer::from_seed([0x11; 32]).map_err(|e| e.to_string())?;
    let region = Ed25519Signer::from_seed([0x22; 32]).map_err(|e| e.to_string())?;
    let region_cert = RegionKeyCert::issue(
        &root,
        "sim-region-marapi",
        region.public_key(),
        1_000,
        9_000_000_000,
    )
    .map_err(|e| e.to_string())?;

    let relay_signer = P256TestSigner::generate().map_err(|e| e.to_string())?;
    let relay_id = [0xD9; 16];
    let relay_cert = gfc_trust::cert::DeviceCert::issue(
        &region,
        relay_id,
        "sim-region-marapi",
        relay_signer.public_key_bytes(),
        1_000,
        9_000_000_000,
    )
    .map_err(|e| e.to_string())?;

    let revocations = RevocationList::issue(&root, 1, 1_500, BTreeSet::new(), BTreeSet::new())
        .map_err(|e| e.to_string())?;

    let master_key = [0x77; 32];
    let SyntheticBundle {
        raw_records,
        trip_index,
        expected_ids,
        trail,
    } = build_synthetic_bundle(cfg, targets, &master_key, &relay_id);
    let generated_records = raw_records.len() / OBSERVATION_RECORD_LEN;

    let batch_seq = 1u64;
    let digest = compute_bundle_digest(&relay_id, batch_seq, &raw_records);
    let signature = relay_signer.sign(&digest).map_err(|e| e.to_string())?;

    let mut ledger = PresenceLedger::new();
    let now_unix = cfg
        .start_unix
        .saturating_add((cfg.steps as u64).saturating_mul(cfg.step_secs))
        .saturating_add(60);

    let result = ledger
        .ingest_bundle(
            &BundleUpload {
                relay_cert: &relay_cert,
                batch_seq,
                raw_records: &raw_records,
                relay_signature: &signature,
            },
            &root.public_key(),
            &region_cert,
            &revocations,
            &trip_index,
            &trail,
            &root,
            now_unix,
        )
        .map_err(|e| e.to_string())?;

    result
        .receipt
        .verify_for_ids(&root.public_key(), &digest, &result.accepted_ids)
        .map_err(|e| e.to_string())?;

    let crater = LatLon::new(cfg.crater_lat, cfg.crater_lon).map_err(|e| e.to_string())?;
    let radius_km = checked_radius_km(cfg.zone_radius_km)?;
    // A synthetic circle taken straight from the scenario: no MAGMA text is parsed or shown.
    let sim_zone = OfficialZone {
        zone_id: "sim-zone-marapi".to_owned(),
        volcano_code: cfg.volcano_code.clone(),
        mode: OperationalMode::Simulasi,
        source: "gfc-sim (SIMULASI)".to_owned(),
        magma_published_at: now_unix,
        recommendation_text: format!(
            "ZONA SINTETIS radius {radius_km} km dari titik kawah (SIMULASI, bukan zona resmi)."
        ),
        geometry: ZoneGeometry::Circle {
            center: crater,
            radius_meters: radius_km * 1000.0,
        },
    };

    // One snapshot per person: the latest accepted observation of each trip, as
    // `presence_current` does on the server. Feeding every observation would count a hiker
    // once per beacon.
    let mut latest: BTreeMap<[u8; 16], &gfc_ledger::ingest::AcceptedObservation> = BTreeMap::new();
    for obs in ledger.observations() {
        latest
            .entry(obs.trip_id)
            .and_modify(|cur| {
                if (obs.beacon_unix_secs, obs.rx_time) > (cur.beacon_unix_secs, cur.rx_time) {
                    *cur = obs;
                }
            })
            .or_insert(obs);
    }

    let snapshots: Vec<gfc_exposure::headcount::PresenceSnapshot> = latest
        .values()
        .map(|obs| gfc_exposure::headcount::PresenceSnapshot {
            trip_id: obs.trip_id,
            mode: OperationalMode::Simulasi,
            position: LatLon {
                lat: f64::from(obs.rx_lat_e7) * 1e-7,
                lon: f64::from(obs.rx_lon_e7) * 1e-7,
            },
            sos: obs.sos,
            moving: obs.moving,
            off_trail: obs.off_trail,
        })
        .collect();

    let hc = gfc_exposure::headcount::headcount(&sim_zone, &snapshots, OperationalMode::Simulasi)
        .map_err(|e| e.to_string())?;
    let mut root_hex = String::with_capacity(64);
    for b in result.receipt.merkle_root {
        use std::fmt::Write as _;
        let _ = write!(root_hex, "{b:02x}");
    }

    Ok(SimulationReport {
        mode: "SIMULASI".to_owned(),
        scenario_name: cfg.scenario_name.clone(),
        generated_records,
        accepted_count: result.accepted_ids.len().min(expected_ids.len()),
        rejected_count: result.rejected.len(),
        bad_mac_rejects: ledger.reject_count(RejectReason::BadMac),
        replay_rejects: ledger.reject_count(RejectReason::Replay),
        implausible_rejects: ledger.reject_count(RejectReason::Implausible),
        receipt_merkle_root_hex: root_hex,
        hikers: cfg.hikers,
        zone_radius_km: radius_km,
        simulasi_headcount: hc.total_inside,
        forged_hiker: targets.forged.map(|h| h + 1),
        replay_hiker: targets.replay.map(|h| h + 1),
        relay_far_hiker: targets.relay_far.map(|h| h + 1),
    })
}

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Argumen tidak valid: {err}");
            return ExitCode::FAILURE;
        }
    };

    let cfg = match load_scenario_config(&cli) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Gagal memuat konfigurasi simulasi: {err}");
            return ExitCode::FAILURE;
        }
    };

    match run_simulation(&cfg) {
        Ok(report) => {
            if cli.json_output {
                match serde_json::to_string_pretty(&report) {
                    Ok(json) => println!("{json}"),
                    Err(e) => {
                        eprintln!("Gagal menyusun output JSON: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                println!(
                    "mode={} scenario={} hikers={} records={} accepted={} rejected={} \
                     (bad_mac={} replay={} implausible={}) headcount={} zone_km={} merkle_root={}",
                    report.mode,
                    report.scenario_name,
                    report.hikers,
                    report.generated_records,
                    report.accepted_count,
                    report.rejected_count,
                    report.bad_mac_rejects,
                    report.replay_rejects,
                    report.implausible_rejects,
                    report.simulasi_headcount,
                    report.zone_radius_km,
                    report.receipt_merkle_root_hex
                );
                for (name, hiker) in [
                    ("forged", report.forged_hiker),
                    ("replay", report.replay_hiker),
                    ("relay_far", report.relay_far_hiker),
                ] {
                    if let Some(hiker) = hiker {
                        println!("attack={name} hiker=#{hiker}");
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Simulasi gagal: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulation_runs_clean_and_injects_anomaly_modes() {
        let clean = run_simulation(&SimulationConfig {
            hikers: 2,
            steps: 3,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(clean.mode, "SIMULASI");
        assert_eq!(clean.generated_records, 6);
        assert_eq!(clean.accepted_count, 6);
        assert_eq!(clean.rejected_count, 0);

        let attacked = run_simulation(&SimulationConfig {
            hikers: 3,
            steps: 3,
            inject_forged: true,
            inject_replay: true,
            inject_relay_far: true,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(
            (
                attacked.bad_mac_rejects,
                attacked.replay_rejects,
                attacked.implausible_rejects
            ),
            (1, 1, 1)
        );
        assert_eq!(
            (
                attacked.forged_hiker,
                attacked.replay_hiker,
                attacked.relay_far_hiker
            ),
            (Some(1), Some(2), Some(3))
        );
    }

    #[test]
    fn too_few_hikers_for_the_attacks_is_an_error() {
        // Two attacks on one hiker: the replayed copy of a far-relayed beacon would never be
        // counted as a replay, so the run is refused instead of reporting misleading counts.
        let one = SimulationConfig {
            hikers: 1,
            inject_replay: true,
            inject_relay_far: true,
            ..SimulationConfig::default()
        };
        assert!(run_simulation(&one).is_err());

        let two = SimulationConfig {
            hikers: 2,
            inject_forged: true,
            inject_replay: true,
            inject_relay_far: true,
            ..SimulationConfig::default()
        };
        assert!(run_simulation(&two).is_err());
    }

    #[test]
    fn a_single_attack_works_with_one_hiker() {
        let report = run_simulation(&SimulationConfig {
            hikers: 1,
            steps: 4,
            inject_relay_far: true,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(report.implausible_rejects, 1);
        assert_eq!(report.relay_far_hiker, Some(1));
        assert_eq!(report.accepted_count, 3);
        assert_eq!(report.simulasi_headcount, 1);
    }

    #[test]
    fn each_attack_is_rejected_for_its_own_reason_and_spares_real_beacons() {
        let report = run_simulation(&SimulationConfig {
            hikers: 75,
            steps: 4,
            inject_forged: true,
            inject_replay: true,
            inject_relay_far: true,
            ..SimulationConfig::default()
        })
        .unwrap();
        // 300 real records plus one replayed copy.
        assert_eq!(report.generated_records, 301);
        assert_eq!(report.bad_mac_rejects, 1, "forged beacon");
        assert_eq!(report.replay_rejects, 1, "replayed beacon");
        assert_eq!(
            report.implausible_rejects, 1,
            "relay ~22 km from the trail point"
        );
        assert_eq!(report.rejected_count, 3);
        // Only the three attacked records are lost; the relay-far hiker's later beacons are
        // still accepted, so everyone is still counted.
        assert_eq!(report.accepted_count, 298);
        assert_eq!(report.simulasi_headcount, 75);
    }

    #[test]
    fn far_relay_is_rejected_on_its_own() {
        let report = run_simulation(&SimulationConfig {
            hikers: 3,
            steps: 4,
            inject_relay_far: true,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(report.implausible_rejects, 1);
        assert_eq!(report.rejected_count, 1);
        assert_eq!(report.accepted_count, 11);
        assert_eq!(report.simulasi_headcount, 3);
    }

    #[test]
    fn repo_marapi_scenario_is_applied() {
        let mut cfg = SimulationConfig::default();
        apply_scenario(
            include_str!("../../../scenarios/marapi-2023/scenario.toml"),
            &mut cfg,
        )
        .unwrap();
        assert_eq!(cfg.scenario_name, "marapi-2023");
        assert_eq!(cfg.hikers, 75);
        assert_eq!((cfg.crater_lat, cfg.crater_lon), MARAPI_CRATER_MAGMA);
        assert!((cfg.zone_radius_km - 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn cli_overrides_scenario_only_when_given() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../scenarios/marapi-2023/scenario.toml"
        );
        let from_file = parse_args(["--scenario", path].map(str::to_owned)).unwrap();
        assert_eq!(load_scenario_config(&from_file).unwrap().hikers, 75);

        let args = ["--scenario", path, "--hikers", "5", "--steps", "2"].map(str::to_owned);
        let overridden = load_scenario_config(&parse_args(args).unwrap()).unwrap();
        assert_eq!((overridden.hikers, overridden.steps), (5, 2));
        assert_eq!(
            (overridden.crater_lat, overridden.crater_lon),
            MARAPI_CRATER_MAGMA
        );
    }

    #[test]
    fn missing_scenario_file_is_an_error() {
        let cli = parse_args(["--scenario", "tidak/ada/scenario.toml"].map(str::to_owned)).unwrap();
        assert!(load_scenario_config(&cli).is_err());
    }

    #[test]
    fn inline_comments_and_invalid_values() {
        let mut cfg = SimulationConfig::default();
        apply_scenario(
            "[hikers]\ncount = 9   # komentar\n[zone]\nradius_km = 2.5 # km\n",
            &mut cfg,
        )
        .unwrap();
        assert_eq!(cfg.hikers, 9);
        assert!((cfg.zone_radius_km - 2.5).abs() < f64::EPSILON);

        for bad in [
            "[mountain]\ncrater_lat = -0.381\n",
            "[mountain]\ncrater_lat = 91\ncrater_lon = 100\n",
            "[zone]\nradius_km = 0\n",
            "[zone]\nkind = \"sektoral\"\n",
            "[hikers]\ncount = banyak\n",
        ] {
            assert!(
                apply_scenario(bad, &mut SimulationConfig::default()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn headcount_counts_people_not_observations() {
        let report = run_simulation(&SimulationConfig {
            hikers: 75,
            steps: 4,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(report.generated_records, 300);
        assert_eq!(report.accepted_count, 300);
        assert_eq!(report.hikers, 75);
        assert_eq!(report.simulasi_headcount, 75);
    }
}
