//! # gfc-rpc — klien gRPC inti Rust → layanan ML Python
//!
//! Stub dibangkitkan saat build dari `proto/gfc/v1/ml.proto` (satu-satunya
//! kontrak Rust ↔ Python, CLAUDE.md §6.6). Transport: Unix domain socket
//! (`GFC_ML_SOCKET`). Tonic mengompilasi jalur UDS di semua platform, tetapi
//! koneksi UDS hanya berhasil di Unix; di Windows native `connect` selalu
//! gagal — jalankan stack penuh di Linux/WSL2 (`docs/adr/0002-lingkungan-pengembangan.md`).
//!
//! Larangan (CLAUDE.md §2.2, §9): tidak ada RPC yang memprediksi status,
//! erupsi, atau tingkat aktivitas gunung.

use std::time::Duration;

use tonic::transport::{Channel, Endpoint};

/// Tipe hasil generate untuk paket protobuf `gfc.v1`.
pub mod pb {
    #![allow(clippy::all, clippy::pedantic, missing_docs)]
    tonic::include_proto!("gfc.v1");
}

pub use pb::DutyMode;
pub use pb::ml_client::MlClient;

/// Socket bawaan, sama dengan `GFC_ML_SOCKET` di `.env.example`.
pub const DEFAULT_SOCKET: &str = "/tmp/gfc-ml.sock";

/// Parses a GFC mesh duty mode name (`Camp`, `Trek`, `Burst`, `Siaga`,
/// `Cadangan`, `Gateway`) case-insensitively.
#[must_use]
pub fn parse_duty_mode(raw: &str) -> Option<DutyMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "camp" => Some(DutyMode::Camp),
        "trek" => Some(DutyMode::Trek),
        "burst" => Some(DutyMode::Burst),
        "siaga" => Some(DutyMode::Siaga),
        "cadangan" => Some(DutyMode::Cadangan),
        "gateway" => Some(DutyMode::Gateway),
        _ => None,
    }
}

/// Converts a raw proto `duty_mode` integer into its canonical label if valid.
#[must_use]
pub fn duty_mode_name(code: i32) -> Option<&'static str> {
    match DutyMode::try_from(code).ok()? {
        DutyMode::Camp => Some("Camp"),
        DutyMode::Trek => Some("Trek"),
        DutyMode::Burst => Some("Burst"),
        DutyMode::Siaga => Some("Siaga"),
        DutyMode::Cadangan => Some("Cadangan"),
        DutyMode::Gateway => Some("Gateway"),
    }
}

/// Path socket dari `GFC_ML_SOCKET`, atau [`DEFAULT_SOCKET`].
#[must_use]
pub fn socket_path_from_env() -> String {
    std::env::var("GFC_ML_SOCKET").unwrap_or_else(|_| DEFAULT_SOCKET.to_owned())
}

/// Membuka kanal gRPC ke layanan ML di `unix:<socket_path>`.
///
/// # Errors
/// URI tidak valid, socket tidak ada/tidak bisa dibuka, atau platform tanpa
/// dukungan UDS (Windows native).
pub async fn connect(socket_path: &str) -> Result<MlClient<Channel>, tonic::transport::Error> {
    let channel = Endpoint::from_shared(format!("unix:{socket_path}"))?
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(30))
        .connect()
        .await?;
    Ok(MlClient::new(channel))
}

#[cfg(test)]
mod tests {
    use prost::Message;

    use super::*;

    #[test]
    fn generated_messages_roundtrip() {
        let req = pb::BatteryRequest {
            trip_id: "trip-uji".into(),
            history: vec![pb::BatteryPoint {
                t_unix: 1_796_860_800,
                level_pct: 87.5,
                duty_mode: DutyMode::Trek as i32,
                temp_c: Some(14.5),
                rssi_dbm: Some(-72.0),
            }],
            planned_duty_modes: vec![
                DutyMode::Trek as i32,
                DutyMode::Trek as i32,
                DutyMode::Camp as i32,
            ],
            horizon_minutes: 180,
        };
        let bytes = req.encode_to_vec();
        assert_eq!(pb::BatteryRequest::decode(bytes.as_slice()).unwrap(), req);

        let forecast = pb::BatteryForecast {
            p10: vec![80.0, 75.0],
            p50: vec![82.0, 78.0],
            p90: vec![84.0, 81.0],
            empty_eta_unix_p50: 0,
            model: "rafiqalhaa/chronos2-battery-mesh".into(),
            step_minutes: 15,
            empty_eta_unix_p10: None,
            empty_eta_unix_p90: None,
        };
        let fbytes = forecast.encode_to_vec();
        assert_eq!(
            pb::BatteryForecast::decode(fbytes.as_slice()).unwrap(),
            forecast
        );
        assert_eq!(pb::HealthResponse::default().status, "");
    }

    #[test]
    fn duty_mode_helpers_cover_all_modes() {
        assert_eq!(parse_duty_mode("Camp"), Some(DutyMode::Camp));
        assert_eq!(parse_duty_mode(" trek "), Some(DutyMode::Trek));
        assert_eq!(parse_duty_mode("BURST"), Some(DutyMode::Burst));
        assert_eq!(parse_duty_mode("Siaga"), Some(DutyMode::Siaga));
        assert_eq!(parse_duty_mode("Cadangan"), Some(DutyMode::Cadangan));
        assert_eq!(parse_duty_mode("Gateway"), Some(DutyMode::Gateway));
        assert_eq!(parse_duty_mode("unknown"), None);
        assert_eq!(duty_mode_name(4), Some("Cadangan"));
        assert_eq!(duty_mode_name(99), None);
    }

    #[tokio::test]
    async fn connect_to_missing_socket_fails_cleanly() {
        let path = std::env::temp_dir().join("gfc-rpc-test-missing.sock");
        let result = connect(&path.to_string_lossy()).await;
        assert!(result.is_err(), "no server listens on {}", path.display());
    }
}
