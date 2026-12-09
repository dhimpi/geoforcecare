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

pub use pb::ml_client::MlClient;

/// Socket bawaan, sama dengan `GFC_ML_SOCKET` di `.env.example`.
pub const DEFAULT_SOCKET: &str = "/tmp/gfc-ml.sock";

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
                duty_mode: 1,
            }],
            planned_duty_modes: vec![1, 1, 0],
            horizon_minutes: 180,
        };
        let bytes = req.encode_to_vec();
        assert_eq!(pb::BatteryRequest::decode(bytes.as_slice()).unwrap(), req);
        assert_eq!(pb::HealthResponse::default().status, "");
    }

    #[tokio::test]
    async fn connect_to_missing_socket_fails_cleanly() {
        let path = std::env::temp_dir().join("gfc-rpc-test-missing.sock");
        let result = connect(&path.to_string_lossy()).await;
        assert!(result.is_err(), "no server listens on {}", path.display());
    }
}
