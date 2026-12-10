//! Adapter errors. No message ever contains a request URL: the login URL carries
//! `secret_key` in its query string (ADR-0003, decision 4).

use thiserror::Error;

/// Errors returned by the MAGMA adapter. Messages are shown to the team, so they
/// are in Indonesian.
#[derive(Debug, Error)]
pub enum MagmaError {
    /// A required environment variable is missing or invalid.
    #[error("konfigurasi tidak valid: {0}")]
    Config(String),

    /// Login guard: the last successful login is less than an hour old (KTK §3.2).
    #[error(
        "login ditolak guard: login sukses terakhir {elapsed_secs} s lalu (minimal {min_secs} s)"
    )]
    LoginTooSoon {
        /// Seconds since the last successful login.
        elapsed_secs: u64,
        /// Minimum interval between logins.
        min_secs: u64,
    },

    /// Login guard: too many failed logins in the last hour. The server locks the
    /// App ID after 10, so GFC stops well before that.
    #[error("login ditolak guard: {failed} login gagal dalam 1 jam terakhir (batas aman {limit})")]
    TooManyFailedLogins {
        /// Failed logins in the last hour.
        failed: usize,
        /// GFC's own limit.
        limit: usize,
    },

    /// A token endpoint was requested but no usable token is stored.
    #[error("belum ada token yang bisa dipakai; panggil ensure_token() dulu")]
    NoToken,

    /// The path matches no endpoint of the official documentation (KTK §5.1).
    #[error("endpoint tidak tercantum di dokumentasi resmi: {0}")]
    UndocumentedEndpoint(String),

    /// MAGMA answered with a non-2xx status.
    #[error("MAGMA menjawab HTTP {status}: {message}")]
    Http {
        /// HTTP status code.
        status: u16,
        /// `Retry-After` header in seconds, if present (429).
        retry_after_secs: Option<u64>,
        /// Server message, truncated; credentials are redacted.
        message: String,
    },

    /// Network or TLS failure. The URL has been stripped from the message.
    #[error("galat jaringan/TLS: {0}")]
    Transport(String),

    /// The response does not match the documented format.
    #[error("respons tidak bisa diurai: {0}")]
    Parse(String),

    /// Reading or writing the token state file failed.
    #[error("berkas state token: {0}")]
    Io(String),
}

impl From<reqwest::Error> for MagmaError {
    fn from(err: reqwest::Error) -> Self {
        let err = err.without_url();
        let mut msg = err.to_string();
        let mut source = std::error::Error::source(&err);
        while let Some(cause) = source {
            msg.push_str(": ");
            msg.push_str(&cause.to_string());
            source = cause.source();
        }
        MagmaError::Transport(msg)
    }
}
