//! Generates the tonic client for `proto/gfc/v1/ml.proto` (the only Rust ↔
//! Python contract, CLAUDE.md §6.6). Uses the vendored `protoc` binary so the
//! team does not have to install protoc.

use std::error::Error;

const PROTO_ROOT: &str = "../../proto";
const ML_PROTO: &str = "../../proto/gfc/v1/ml.proto";

fn main() -> Result<(), Box<dyn Error>> {
    let mut config = tonic_prost_build::Config::new();
    config.protoc_executable(protoc_bin_vendored::protoc_bin_path()?);

    tonic_prost_build::configure()
        .build_client(true)
        .build_server(false)
        .compile_with_config(config, &[ML_PROTO], &[PROTO_ROOT])?;

    println!("cargo:rerun-if-changed={ML_PROTO}");
    Ok(())
}
