//! Configuration and connection settings for the Python ML gRPC service (`gfc-rpc`).

use std::time::Duration;

use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Ml {
    /// Unix domain socket path for `ml/src/gfc_ml/server.py`.
    #[env("GFC_ML_SOCKET", default = "/tmp/gfc-ml.sock")]
    pub socket: String,

    /// Whether outbound gRPC calls to the ML service are enabled.
    #[env("GFC_ML_ENABLED", default = true)]
    pub enabled: bool,

    /// Request timeout in milliseconds before falling back to local rules.
    #[env("GFC_ML_TIMEOUT_MS", default = 5000)]
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct MlGateway {
    pub socket: String,
    pub enabled: bool,
    pub timeout: Duration,
}

#[laravel::container::singleton]
async fn ml_gateway(config: Section<Ml>) -> laravel::Result<MlGateway> {
    let timeout_ms = config.timeout_ms.clamp(100, 30_000);
    Ok(MlGateway {
        socket: config.socket.clone(),
        enabled: config.enabled,
        timeout: Duration::from_millis(timeout_ms),
    })
}
