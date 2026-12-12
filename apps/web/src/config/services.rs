use laravel::config::Section;
use laravel::time::ExactDuration;

pub const DEVICE_CERT_TTL_SECS: u64 = 9_000_000_000;

pub struct TrustAnchors {
    pub root_signer: gfc_trust::cert::Ed25519Signer,
    pub root_public_key: [u8; 32],
    pub region_cert: gfc_trust::cert::RegionKeyCert,
    pub region_signer: gfc_trust::cert::Ed25519Signer,
    pub receipt_signer: gfc_trust::cert::Ed25519Signer,
    pub admin_token: Option<String>,
    /// Server-configured active mode for trust sync. Never derived from client input.
    pub operating_mode: gfc_exposure::OperationalMode,
}

#[laravel::container::singleton]
async fn trust_anchors(config: Section<Gfc>) -> laravel::Result<TrustAnchors> {
    // Outside the testing environment the server must not start with missing
    // critical configuration. These checks name the variable but never echo its
    // value, and there is no fallback to the testing seeds.
    require_outside_testing(&config, "GFC_ADMIN_TOKEN", config.admin_token.as_deref())?;
    require_outside_testing(&config, "DATABASE_URL", config.database_url.as_deref())?;
    reject_known_test_values(&config)?;

    let root_seed = decode_seed("GFC_ROOT_SEED", config.root_seed.as_deref())?;
    let region_seed = decode_seed("GFC_REGION_SEED", config.region_seed.as_deref())?;
    let receipt_seed = decode_seed("GFC_RECEIPT_SEED", config.receipt_seed.as_deref())?;

    let root = gfc_trust::cert::Ed25519Signer::from_seed(root_seed)?;
    let region_signer = gfc_trust::cert::Ed25519Signer::from_seed(region_seed)?;
    let receipt_signer = gfc_trust::cert::Ed25519Signer::from_seed(receipt_seed)?;

    let region_cert = gfc_trust::cert::RegionKeyCert::issue(
        &root,
        &config.region_id,
        region_signer.public_key(),
        0,
        DEVICE_CERT_TTL_SECS,
    )?;
    let root_public_key = root.public_key();
    let operating_mode = parse_operating_mode(&config.operating_mode)?;

    Ok(TrustAnchors {
        root_signer: root,
        root_public_key,
        region_cert,
        region_signer,
        receipt_signer,
        admin_token: config.admin_token.clone(),
        operating_mode,
    })
}

/// Rejects a missing/blank variable unless `APP_ENV=testing`. The message names
/// the variable only, so a misconfiguration never prints a secret.
fn require_outside_testing(config: &Gfc, name: &str, value: Option<&str>) -> laravel::Result<()> {
    if config.app_env.trim().eq_ignore_ascii_case("testing") {
        return Ok(());
    }
    if value.is_none_or(|value| value.trim().is_empty()) {
        return Err(laravel::Error::msg(format!(
            "{name} must be set when APP_ENV is not testing"
        )));
    }
    Ok(())
}

/// Seeds and admin tokens that ship with the repo for tests/CI. Reusing them
/// outside `APP_ENV=testing` would give a deployment a publicly known root key
/// or admin token, so startup refuses them. The error names the variable only.
const TEST_ROOT_SEED: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const TEST_REGION_SEED: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const TEST_RECEIPT_SEED: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const TEST_ADMIN_TOKENS: [&str; 2] = ["test-admin-token", "ci-test-admin-token"];

fn reject_known_test_values(config: &Gfc) -> laravel::Result<()> {
    if config.app_env.trim().eq_ignore_ascii_case("testing") {
        return Ok(());
    }

    let seeds = [
        ("GFC_ROOT_SEED", config.root_seed.as_deref(), TEST_ROOT_SEED),
        ("GFC_REGION_SEED", config.region_seed.as_deref(), TEST_REGION_SEED),
        ("GFC_RECEIPT_SEED", config.receipt_seed.as_deref(), TEST_RECEIPT_SEED),
    ];
    for (name, value, known) in seeds {
        if value.is_some_and(|value| value.trim().eq_ignore_ascii_case(known)) {
            return Err(known_test_value(name));
        }
    }

    if config.admin_token.as_deref().is_some_and(|value| {
        TEST_ADMIN_TOKENS
            .iter()
            .any(|token| value.trim().eq_ignore_ascii_case(token))
    }) {
        return Err(known_test_value("GFC_ADMIN_TOKEN"));
    }

    Ok(())
}

fn known_test_value(name: &str) -> laravel::Error {
    laravel::Error::msg(format!(
        "{name} must not use a known test value when APP_ENV is not testing"
    ))
}

/// Parses `GFC_OPERATING_MODE`. Defaults to SIMULASI; `LIVE` must be explicit.
/// Any other value is a startup error so a typo never silently runs SIMULASI.
fn parse_operating_mode(raw: &str) -> laravel::Result<gfc_exposure::OperationalMode> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "" | "SIMULASI" | "SIMULATION" => Ok(gfc_exposure::OperationalMode::Simulasi),
        "LIVE" => Ok(gfc_exposure::OperationalMode::Live),
        other => Err(laravel::Error::msg(format!(
            "GFC_OPERATING_MODE must be LIVE or SIMULASI, got {other}"
        ))),
    }
}

fn decode_seed(name: &str, raw: Option<&str>) -> laravel::Result<[u8; 32]> {
    let Some(raw) = raw.filter(|value| !value.trim().is_empty()) else {
        return Err(laravel::Error::msg(format!(
            "{name} must be set to a hex-encoded 32-byte Ed25519 seed"
        )));
    };
    decode_hex32(raw.trim()).ok_or_else(|| laravel::Error::msg(format!("{name} must be 64 hex characters")))
}

fn decode_hex32(raw: &str) -> Option<[u8; 32]> {
    if raw.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let (chunks, _) = raw.as_bytes().as_chunks::<2>();
    for (index, chunk) in chunks.iter().enumerate() {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        out[index] = (hi << 4) | lo;
    }
    Some(out)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Gfc {
    /// Current application environment. Unset defaults to `production` so that
    /// required production configuration is enforced rather than silently skipped.
    #[env("APP_ENV", default = "production")]
    pub app_env: String,

    /// PostgreSQL connection URL. Required outside the testing environment; the
    /// startup guard rejects a missing value instead of falling back silently.
    #[env("DATABASE_URL")]
    pub database_url: Option<String>,

    /// How old a 13-byte beacon may be before the server rejects it.
    #[env("GFC_MAX_PACKET_AGE", seconds, default = 300)]
    pub max_packet_age: ExactDuration,

    /// How long a packet fingerprint stays in the replay cache.
    #[env("GFC_DEDUP_TTL", seconds, default = 86400)]
    pub dedup_ttl: ExactDuration,

    /// Ed25519 seed used to sign EWS frames, hex encoded.
    #[env("GFC_EWS_SIGNING_KEY")]
    pub ews_signing_key: Option<String>,

    /// Ed25519 public key used to verify EWS frames, hex encoded.
    #[env("GFC_EWS_VERIFYING_KEY")]
    pub ews_verifying_key: Option<String>,

    /// Bearer token required by the slot registration and EWS signing routes.
    #[env("GFC_ADMIN_TOKEN")]
    pub admin_token: Option<String>,

    /// Hex-encoded 32-byte Ed25519 seed for the offline root key.
    #[env("GFC_ROOT_SEED")]
    pub root_seed: Option<String>,

    /// Hex-encoded 32-byte Ed25519 seed for the regional key.
    #[env("GFC_REGION_SEED")]
    pub region_seed: Option<String>,

    /// Hex-encoded 32-byte Ed25519 seed used to sign custody receipts.
    #[env("GFC_RECEIPT_SEED")]
    pub receipt_seed: Option<String>,

    /// Region identifier embedded in issued device certificates.
    #[env("GFC_REGION_ID", default = "tn-semeru")]
    pub region_id: String,

    /// Active operational mode for trust sync (`LIVE` or `SIMULASI`). Defaults
    /// to SIMULASI; LIVE must be set explicitly by the operator and is never
    /// taken from client input (query, header, or body).
    #[env("GFC_OPERATING_MODE", default = "SIMULASI")]
    pub operating_mode: String,

    /// Redis key that stores the highest EWS alert id accepted so far.
    #[env("GFC_EWS_LAST_ALERT_ID_KEY", default = "gfc:ews:last_alert_id")]
    pub ews_last_alert_id_key: String,

    /// Approximate cap for the verified event stream.
    #[env("GFC_STREAM_MAXLEN", default = 10000)]
    pub stream_maxlen: u64,
}
