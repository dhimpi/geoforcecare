use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Gfc {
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

    /// Redis key that stores the highest EWS alert id accepted so far.
    #[env("GFC_EWS_LAST_ALERT_ID_KEY", default = "gfc:ews:last_alert_id")]
    pub ews_last_alert_id_key: String,

    /// Approximate cap for the verified event stream.
    #[env("GFC_STREAM_MAXLEN", default = 10000)]
    pub stream_maxlen: u64,
}
