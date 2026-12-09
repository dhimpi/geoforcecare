//! Error type shared by every codec in this crate.

/// Reasons a beacon, observation record or BLE payload is rejected.
///
/// Verification of a beacon checks, in this order: version → pseudonym →
/// MAC → epoch bits → field ranges. Only the first failing check is
/// reported. [`ProtocolError::code`] gives a stable machine-readable code
/// (used by test vectors, the ledger's reject counters and Kotlin tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProtocolError {
    /// The 2-bit version field is not `0b01` (v1).
    #[error("unsupported beacon version {0:#04b}")]
    UnsupportedVersion(u8),

    /// The cleartext pseudonym does not belong to these keys at this epoch
    /// (wrong trip, or replayed in another epoch).
    #[error("pseudonym does not match the keys and epoch")]
    PseudonymMismatch,

    /// The 40-bit truncated AES-CMAC does not verify.
    #[error("MAC verification failed")]
    BadMac,

    /// The decrypted `epoch & 0b111` does not match the verification epoch.
    #[error("decrypted epoch bits do not match the verification epoch")]
    EpochMismatch,

    /// A field is outside its documented range.
    #[error("field `{field}` out of range: {value} > {max}")]
    FieldOutOfRange {
        /// Field name as in `docs/PROTOCOL.md`.
        field: &'static str,
        /// Offending value.
        value: u32,
        /// Largest allowed value.
        max: u32,
    },

    /// Input slice has the wrong length.
    #[error("invalid length: expected {expected} bytes, got {actual}")]
    InvalidLength {
        /// Required length in bytes.
        expected: usize,
        /// Received length in bytes.
        actual: usize,
    },

    /// Latitude/longitude outside ±90° / ±180°.
    #[error("coordinate out of range")]
    CoordinateOutOfRange,

    /// BLE AD structure is not a GFC manufacturer-specific data element.
    #[error("not a GFC manufacturer-specific data AD structure")]
    NotGfcAdvertisement,
}

impl ProtocolError {
    /// Stable snake_case code for logs, counters and cross-language tests.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedVersion(_) => "unsupported_version",
            Self::PseudonymMismatch => "pseudonym_mismatch",
            Self::BadMac => "bad_mac",
            Self::EpochMismatch => "epoch_mismatch",
            Self::FieldOutOfRange { .. } => "field_out_of_range",
            Self::InvalidLength { .. } => "invalid_length",
            Self::CoordinateOutOfRange => "coordinate_out_of_range",
            Self::NotGfcAdvertisement => "not_gfc_advertisement",
        }
    }
}
