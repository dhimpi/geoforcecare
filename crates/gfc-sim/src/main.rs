//! # gfc-sim — simulator pendaki SINTETIS & replay (CLAUDE.md §6.8)
//!
//! Membangkitkan jejak pendaki sintetis dan observasi relay BLE berlabel
//! `SIMULASI`, mengenkripsi beacon dengan `gfc-protocol`, serta mendukung
//! injeksi skenario anomali (`--inject-forged`, `--inject-replay`,
//! `--inject-relay-far`) untuk pengujian dan demo.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use gfc_exposure::{LatLon, OperationalMode};
use gfc_ledger::ingest::{
    BundleUpload, NoopTrailLocator, PresenceLedger, TripIndex, compute_bundle_digest,
};
use gfc_ledger::reject::RejectReason;
use gfc_protocol::{
    BeaconFields, BeaconKeys, ID_LEN, OBSERVATION_RECORD_LEN, ObservationRecord, derive_device_key,
    derive_trip_keys, encode, epoch_of, minute_of, observation_id,
};
use gfc_trust::cert::{Ed25519Signer, P256TestSigner, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use serde::{Deserialize, Serialize};

/// Konfigurasi simulasi yang dieksekusi (`mode` selalu `SIMULASI`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub mode: String,
    pub scenario_name: String,
    pub volcano_code: String,
    pub start_unix: u64,
    pub step_secs: u64,
    pub steps: usize,
    pub hikers: usize,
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
    pub receipt_merkle_root_hex: String,
    pub simulasi_headcount: usize,
}

#[derive(Debug, Clone)]
struct CliArgs {
    scenario_path: Option<PathBuf>,
    hikers: usize,
    steps: usize,
    inject_forged: bool,
    inject_replay: bool,
    inject_relay_far: bool,
    json_output: bool,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<CliArgs, String> {
    let mut cli = CliArgs {
        scenario_path: None,
        hikers: 3,
        steps: 4,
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
                cli.hikers = val
                    .parse::<usize>()
                    .map_err(|_| format!("nilai --hikers tidak valid: {val}"))?
                    .clamp(1, 64);
            }
            "--steps" => {
                let val = iter
                    .next()
                    .ok_or_else(|| "--steps memerlukan angka bulat".to_owned())?;
                cli.steps = val
                    .parse::<usize>()
                    .map_err(|_| format!("nilai --steps tidak valid: {val}"))?
                    .clamp(1, 30);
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
    if let Some(path) = &cli.scenario_path
        && path.exists()
    {
        let raw = fs::read_to_string(path)
            .map_err(|e| format!("gagal membaca skenario {}: {e}", path.display()))?;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"');
                match key {
                    "name" | "scenario_name" => cfg.scenario_name = val.to_owned(),
                    "volcano_code" => cfg.volcano_code = val.to_owned(),
                    "start_unix" => {
                        if let Ok(n) = val.parse::<u64>() {
                            cfg.start_unix = n;
                        }
                    }
                    "step_secs" => {
                        if let Ok(n) = val.parse::<u64>()
                            && n > 0
                        {
                            cfg.step_secs = n;
                        }
                    }
                    "steps" => {
                        if let Ok(n) = val.parse::<usize>()
                            && n > 0
                        {
                            cfg.steps = n.clamp(1, 30);
                        }
                    }
                    "hikers" => {
                        if let Ok(n) = val.parse::<usize>()
                            && n > 0
                        {
                            cfg.hikers = n.clamp(1, 64);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    cfg.mode = "SIMULASI".to_owned();
    cfg.hikers = cli.hikers;
    cfg.steps = cli.steps;
    cfg.inject_forged = cli.inject_forged;
    cfg.inject_replay = cli.inject_replay;
    cfg.inject_relay_far = cli.inject_relay_far;
    Ok(cfg)
}

/// Membangkitkan bundel rekaman 27-byte sintetis beserta indeks trip yang sesuai.
#[must_use]
pub fn build_synthetic_bundle(
    cfg: &SimulationConfig,
    master_key: &[u8; 32],
    relay_device_id: &[u8; 16],
) -> (Vec<u8>, TripIndex, Vec<[u8; ID_LEN]>) {
    let mut trip_index = TripIndex::new();
    let mut raw_records = Vec::new();
    let mut expected_ids = Vec::new();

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

        for (h_idx, (_trip_id, keys)) in hiker_keys.iter().enumerate() {
            let seg_no = u16::try_from((step + h_idx * 3) % 64).unwrap_or(0);
            let offset = u8::try_from((step * 11 + h_idx * 7) % 64).unwrap_or(0);
            let battery = u8::try_from(7 - (step % 4)).unwrap_or(5);

            let fields = BeaconFields::new(seg_no, offset, battery, minute)
                .unwrap_or_else(|_| {
                    BeaconFields::new(0, 0, 5, 0).unwrap_or_else(|_| unreachable!())
                })
                .with_moving(true);

            let mut beacon = encode(keys, epoch, &fields);
            if cfg.inject_forged && h_idx == 0 && step == 0 {
                // Rusak bit MAC terakhir untuk mensimulasikan beacon palsu/terkorupsi.
                beacon[12] ^= 0xFF;
            }

            let base_lat_e7: i32 =
                -3_850_000 - i32::try_from(step * 400 + h_idx * 600).unwrap_or(0);
            let base_lon_e7: i32 = 1_004_700_000 + i32::try_from(h_idx * 500).unwrap_or(0);
            let (rx_lat_e7, rx_lon_e7) = if cfg.inject_relay_far && h_idx == 0 && step == 0 {
                // Geser posisi relay ~22 km untuk memicu penolakan Implausible.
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

            if cfg.inject_replay && h_idx == 0 && step == 0 {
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

    (raw_records, trip_index, expected_ids)
}

/// Menjalankan simulasi penuh ke `PresenceLedger` dan menghitung `headcount` mode `SIMULASI`.
pub fn run_simulation(cfg: &SimulationConfig) -> Result<SimulationReport, String> {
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
    let (raw_records, trip_index, expected_ids) =
        build_synthetic_bundle(cfg, &master_key, &relay_id);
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
            &NoopTrailLocator,
            &root,
            now_unix,
        )
        .map_err(|e| e.to_string())?;

    result
        .receipt
        .verify_for_ids(&root.public_key(), &digest, &result.accepted_ids)
        .map_err(|e| e.to_string())?;

    let crater = LatLon::new(-0.3808, 100.4736).map_err(|e| e.to_string())?;
    let sim_zone = gfc_exposure::zone::OfficialZone::from_magma_recommendation(
        "sim-zone-marapi",
        &cfg.volcano_code,
        OperationalMode::Simulasi,
        "gfc-sim (SIMULASI)",
        now_unix,
        crater,
        "Zona simulasi radius 15 km dari pusat aktivitas (SIMULASI).",
    );

    let snapshots: Vec<gfc_exposure::headcount::PresenceSnapshot> = ledger
        .observations()
        .iter()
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
        receipt_merkle_root_hex: root_hex,
        simulasi_headcount: hc.total_inside,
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
                    "mode={} scenario={} records={} accepted={} rejected={} merkle_root={}",
                    report.mode,
                    report.scenario_name,
                    report.generated_records,
                    report.accepted_count,
                    report.rejected_count,
                    report.receipt_merkle_root_hex
                );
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
            hikers: 2,
            steps: 3,
            inject_forged: true,
            inject_replay: true,
            inject_relay_far: true,
            ..SimulationConfig::default()
        })
        .unwrap();
        assert_eq!(attacked.bad_mac_rejects, 2);
    }
}
