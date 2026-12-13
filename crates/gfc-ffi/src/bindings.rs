//! Tipe & fungsi yang diekspos ke Kotlin melalui UniFFI.
//! Semua kriptografi dan protokol diproses oleh `gfc-protocol`, `gfc-trust`,
//! dan `gfc-ledger` tanpa kunci privat perangkat masuk ke Rust.

use std::sync::{Arc, RwLock};

use gfc_ledger::ingest::compute_bundle_digest;
use gfc_ledger::receipt::CustodyReceipt;
use gfc_protocol as proto;
use gfc_trust::TrustError;
use gfc_trust::alert::{AlertMode, EWS_COMPACT_PAYLOAD_LEN, SignedAlert, verify_ews_payload};
use gfc_trust::cert::{DeviceCert, ED25519_KEY_LEN, RegionKeyCert};
use gfc_trust::revocation::{RevocationList, RevocationState};
use zeroize::Zeroizing;

/// Kesalahan yang terlihat di Kotlin melalui batas UniFFI.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum GfcError {
    /// Beacon atau rekaman ditolak oleh `gfc-protocol`.
    #[error("{code}: {detail}")]
    Protocol {
        /// Kode stabil snake_case.
        code: String,
        /// Pesan untuk log developer.
        detail: String,
    },
    /// Sertifikat, peringatan dini, atau revokasi ditolak oleh `gfc-trust`.
    #[error("{code}: {detail}")]
    Trust {
        /// Kode stabil snake_case (`bad_signature`, `expired`, `mode_mismatch`, `revoked`, `downgrade`, dll).
        code: String,
        /// Pesan untuk log developer.
        detail: String,
    },
    /// Input JSON atau parameter FFI tidak valid.
    #[error("{code}: {detail}")]
    InvalidInput {
        /// Kode stabil snake_case.
        code: String,
        /// Pesan untuk log developer.
        detail: String,
    },
}

impl From<proto::ProtocolError> for GfcError {
    fn from(err: proto::ProtocolError) -> Self {
        Self::Protocol {
            code: err.code().to_owned(),
            detail: err.to_string(),
        }
    }
}

fn trust_error_code(err: &TrustError) -> &'static str {
    match err {
        TrustError::KeyIo(_) => "key_io",
        TrustError::InvalidKeyMaterial(_) => "invalid_key_material",
        TrustError::InvalidSignature => "bad_signature",
        TrustError::Expired => "expired",
        TrustError::NotYetValid => "not_yet_valid",
        TrustError::ModeMismatch { .. } => "mode_mismatch",
        TrustError::RegionMismatch => "region_mismatch",
        TrustError::StaleRevocationSequence { .. } => "downgrade",
        TrustError::BrokenTransparencyChain { .. } => "broken_transparency_chain",
        TrustError::EmptyAlertText => "empty_alert_text",
        TrustError::InvalidVolcanoCode => "invalid_volcano_code",
    }
}

impl From<TrustError> for GfcError {
    fn from(err: TrustError) -> Self {
        Self::Trust {
            code: trust_error_code(&err).to_owned(),
            detail: err.to_string(),
        }
    }
}

fn fixed<const N: usize>(bytes: &[u8]) -> Result<[u8; N], GfcError> {
    <[u8; N]>::try_from(bytes).map_err(|_| {
        proto::ProtocolError::InvalidLength {
            expected: N,
            actual: bytes.len(),
        }
        .into()
    })
}

fn parse_alert_mode(mode: &str) -> Result<AlertMode, GfcError> {
    match mode.trim().to_ascii_uppercase().as_str() {
        "LIVE" => Ok(AlertMode::Live),
        "SIMULASI" | "SIMULATION" => Ok(AlertMode::Simulasi),
        _ => Err(GfcError::InvalidInput {
            code: "invalid_mode".to_owned(),
            detail: "expected LIVE or SIMULASI".to_owned(),
        }),
    }
}

/// Penyimpan akar kepercayaan dan status pencabutan monotonik di perangkat Android.
#[derive(uniffi::Object)]
pub struct TrustStore {
    root_public_key: [u8; ED25519_KEY_LEN],
    revocation_state: RwLock<Option<RevocationState>>,
}

#[uniffi::export]
impl TrustStore {
    /// Membuat `TrustStore` dengan kunci publik akar Ed25519 32 byte yang di-pin.
    ///
    /// # Errors
    /// `invalid_length` bila `root_public_key` bukan 32 byte.
    #[uniffi::constructor]
    pub fn new(root_public_key: Vec<u8>) -> Result<Arc<Self>, GfcError> {
        let root_pk = fixed::<ED25519_KEY_LEN>(&root_public_key)?;
        Ok(Arc::new(Self {
            root_public_key: root_pk,
            revocation_state: RwLock::new(None),
        }))
    }

    /// Mengembalikan kunci publik akar Ed25519 32 byte yang terpasang.
    #[must_use]
    pub fn root_public_key(&self) -> Vec<u8> {
        self.root_public_key.to_vec()
    }

    /// Memuat atau memperbarui `RevocationList` JSON dengan perlindungan anti-rollback.
    ///
    /// # Errors
    /// `bad_signature` bila tanda tangan akar tidak sah, atau `downgrade` bila `seq_no` tidak meningkat.
    pub fn apply_revocation_list_json(&self, revocation_json: String) -> Result<u64, GfcError> {
        let list: RevocationList =
            serde_json::from_str(&revocation_json).map_err(|err| GfcError::InvalidInput {
                code: "invalid_json".to_owned(),
                detail: format!("invalid revocation_json: {err}"),
            })?;
        let next_seq = list.seq_no;

        let mut guard = self
            .revocation_state
            .write()
            .map_err(|_| GfcError::InvalidInput {
                code: "lock_poisoned".to_owned(),
                detail: "trust store revocation lock poisoned".to_owned(),
            })?;

        match &mut *guard {
            Some(state) => {
                state.apply_update(list, &self.root_public_key)?;
            }
            None => {
                let state = RevocationState::new(list, &self.root_public_key)?;
                *guard = Some(state);
            }
        }

        Ok(next_seq)
    }

    /// Mengecek apakah `device_id` 16 byte telah dicabut pada daftar revokasi terakhir.
    ///
    /// # Errors
    /// `invalid_length` bila `device_id` bukan 16 byte.
    pub fn is_device_revoked(&self, device_id: Vec<u8>) -> Result<bool, GfcError> {
        let dev_id = fixed::<16>(&device_id)?;
        let guard = self
            .revocation_state
            .read()
            .map_err(|_| GfcError::InvalidInput {
                code: "lock_poisoned".to_owned(),
                detail: "trust store revocation lock poisoned".to_owned(),
            })?;
        Ok(guard
            .as_ref()
            .is_some_and(|state| state.current().is_device_revoked(&dev_id)))
    }

    /// Mengecek apakah `trip_id` 16 byte telah dicabut pada daftar revokasi terakhir.
    ///
    /// # Errors
    /// `invalid_length` bila `trip_id` bukan 16 byte.
    pub fn is_trip_revoked(&self, trip_id: Vec<u8>) -> Result<bool, GfcError> {
        let id = fixed::<16>(&trip_id)?;
        let guard = self
            .revocation_state
            .read()
            .map_err(|_| GfcError::InvalidInput {
                code: "lock_poisoned".to_owned(),
                detail: "trust store revocation lock poisoned".to_owned(),
            })?;
        Ok(guard
            .as_ref()
            .is_some_and(|state| state.current().is_trip_revoked(&id)))
    }
}

/// Hasil verifikasi peringatan resmi (`SignedAlert`) untuk ditampilkan di UI Android.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AlertVerdictRecord {
    pub alert_id: String,
    pub mode: String,
    pub source: String,
    pub volcano_code: String,
    pub level_text: String,
    pub recommendation_text: String,
    pub zone_ref: String,
    pub expires_at: u64,
}

/// Memverifikasi `SignedAlert` JSON (tanda tangan Ed25519, mode `LIVE`/`SIMULASI`,
/// teks verbatim, dan TTL dengan toleransi `max_clock_skew_secs`).
///
/// # Errors
/// `bad_signature`, `mode_mismatch`, `expired`, atau `invalid_json`.
#[uniffi::export]
pub fn verify_signed_alert(
    signing_public_key: Vec<u8>,
    signed_alert_json: String,
    now_unix: u64,
    expected_mode: String,
    max_clock_skew_secs: u64,
) -> Result<AlertVerdictRecord, GfcError> {
    let pubkey = fixed::<ED25519_KEY_LEN>(&signing_public_key)?;
    let mode = parse_alert_mode(&expected_mode)?;
    let alert: SignedAlert =
        serde_json::from_str(&signed_alert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid signed_alert_json: {err}"),
        })?;

    let effective_now = now_unix.saturating_sub(max_clock_skew_secs);
    alert.verify(&pubkey, mode, effective_now)?;

    Ok(AlertVerdictRecord {
        alert_id: alert.alert_id,
        mode: alert.mode.as_str().to_owned(),
        source: alert.source,
        volcano_code: alert.volcano_code,
        level_text: alert.level_text,
        recommendation_text: alert.recommendation_text,
        zone_ref: alert.zone_ref,
        expires_at: alert.gfc_signed_at.saturating_add(alert.ttl_secs),
    })
}

/// Memverifikasi rantai sertifikat `Root -> RegionKeyCert -> DeviceCert` serta
/// memastikan perangkat belum dicabut pada `TrustStore`.
///
/// # Errors
/// `bad_signature`, `expired`, `not_yet_valid`, `region_mismatch`, `revoked`, atau `invalid_json`.
#[uniffi::export]
pub fn verify_device_chain(
    store: &TrustStore,
    region_cert_json: String,
    device_cert_json: String,
    now_unix: u64,
) -> Result<Vec<u8>, GfcError> {
    let region_cert: RegionKeyCert =
        serde_json::from_str(&region_cert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid region_cert_json: {err}"),
        })?;
    let device_cert: DeviceCert =
        serde_json::from_str(&device_cert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid device_cert_json: {err}"),
        })?;

    device_cert.verify_chain(&store.root_public_key, &region_cert, now_unix)?;

    if store.is_device_revoked(device_cert.device_id.to_vec())? {
        return Err(GfcError::Trust {
            code: "revoked".to_owned(),
            detail: "device_id is present in revocation list".to_owned(),
        });
    }

    Ok(device_cert.device_id.to_vec())
}

/// Isi beacon dalam bentuk record Kotlin (field publik).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct BeaconFieldsRecord {
    pub seg_no: u16,
    pub offset: u8,
    pub sos: bool,
    pub moving: bool,
    pub off_trail: bool,
    pub alert_ack: bool,
    pub battery_level: u8,
    pub minute: u8,
}

impl TryFrom<BeaconFieldsRecord> for proto::BeaconFields {
    type Error = GfcError;

    fn try_from(r: BeaconFieldsRecord) -> Result<Self, GfcError> {
        Ok(
            proto::BeaconFields::new(r.seg_no, r.offset, r.battery_level, r.minute)?
                .with_sos(r.sos)
                .with_moving(r.moving)
                .with_off_trail(r.off_trail)
                .with_alert_ack(r.alert_ack),
        )
    }
}

impl From<proto::BeaconFields> for BeaconFieldsRecord {
    fn from(f: proto::BeaconFields) -> Self {
        Self {
            seg_no: f.seg_no(),
            offset: f.offset(),
            sos: f.sos(),
            moving: f.moving(),
            off_trail: f.off_trail(),
            alert_ack: f.alert_ack(),
            battery_level: f.battery_level(),
            minute: f.minute(),
        }
    }
}

/// Menurunkan `K_trip` 32 byte dari `K_device` 16 byte dan `trip_id`.
///
/// # Errors
/// `invalid_length` bila `k_device` bukan 16 byte.
#[uniffi::export]
pub fn derive_trip_key(k_device: Vec<u8>, trip_id: Vec<u8>) -> Result<Vec<u8>, GfcError> {
    let k_dev = Zeroizing::new(fixed::<16>(&k_device)?);
    let k_trip = proto::derive_trip_key(&k_dev, &trip_id);
    Ok(k_trip.to_vec())
}

/// Kunci beacon satu trip. Material kunci tetap di memori Rust (di-zeroize
/// saat objek dilepas) dan tidak pernah dikembalikan ke Kotlin.
#[derive(uniffi::Object)]
pub struct TripBeaconKeys(proto::BeaconKeys);

#[uniffi::export]
impl TripBeaconKeys {
    /// Dari `K_trip` 32 byte (diterima saat aktivasi, disimpan terbungkus Keystore).
    ///
    /// # Errors
    /// `invalid_length` bila `k_trip` bukan 32 byte.
    #[uniffi::constructor]
    pub fn from_trip_key(k_trip: Vec<u8>) -> Result<Arc<Self>, GfcError> {
        let k_trip = Zeroizing::new(k_trip);
        let key = Zeroizing::new(fixed::<32>(&k_trip)?);
        Ok(Arc::new(Self(proto::BeaconKeys::from_trip_key(&key))))
    }

    /// Dari tiga kunci mentah 16 byte (dipakai test vector negatif).
    ///
    /// # Errors
    /// `invalid_length` bila salah satu kunci bukan 16 byte.
    #[uniffi::constructor]
    pub fn from_raw_keys(
        k_id: Vec<u8>,
        k_enc: Vec<u8>,
        k_mac: Vec<u8>,
    ) -> Result<Arc<Self>, GfcError> {
        let (k_id, k_enc, k_mac) = (
            Zeroizing::new(k_id),
            Zeroizing::new(k_enc),
            Zeroizing::new(k_mac),
        );
        let k_id = Zeroizing::new(fixed::<16>(&k_id)?);
        let k_enc = Zeroizing::new(fixed::<16>(&k_enc)?);
        let k_mac = Zeroizing::new(fixed::<16>(&k_mac)?);
        Ok(Arc::new(Self(proto::BeaconKeys::from_bytes(
            &k_id, &k_enc, &k_mac,
        ))))
    }

    /// Pseudonim berotasi pada `epoch`.
    #[must_use]
    pub fn pseudonym(&self, epoch: u64) -> u32 {
        proto::pseudonym(&self.0, epoch)
    }

    /// Enkode beacon 13 byte.
    ///
    /// # Errors
    /// `field_out_of_range` bila field di luar rentang.
    pub fn encode(&self, epoch: u64, fields: BeaconFieldsRecord) -> Result<Vec<u8>, GfcError> {
        let fields = proto::BeaconFields::try_from(fields)?;
        Ok(proto::encode(&self.0, epoch, &fields).to_vec())
    }

    /// Verifikasi + dekripsi beacon 13 byte.
    ///
    /// # Errors
    /// Kode penolakan dari `gfc-protocol` (mis. `bad_mac`, `pseudonym_mismatch`).
    pub fn decode_verify(
        &self,
        epoch: u64,
        packet: Vec<u8>,
    ) -> Result<BeaconFieldsRecord, GfcError> {
        let packet = fixed::<{ proto::PACKET_LEN }>(&packet)?;
        Ok(proto::decode_verify(&self.0, epoch, &packet)?.into())
    }
}

/// Membungkus beacon 13 byte menjadi payload BLE Manufacturer Specific Data.
///
/// # Errors
/// `invalid_length` bila beacon bukan 13 byte.
#[uniffi::export]
pub fn build_ble_manufacturer_ad(beacon: Vec<u8>) -> Result<Vec<u8>, GfcError> {
    let pkt = fixed::<{ proto::PACKET_LEN }>(&beacon)?;
    Ok(proto::ble_manufacturer_ad(&pkt).to_vec())
}

/// Mengekstrak beacon 13 byte dari BLE Manufacturer Specific Data.
///
/// # Errors
/// `invalid_length` atau header/company ID tidak cocok.
#[uniffi::export]
pub fn parse_ble_manufacturer_ad(ad_bytes: Vec<u8>) -> Result<Vec<u8>, GfcError> {
    Ok(proto::parse_ble_manufacturer_ad(&ad_bytes)?.to_vec())
}

/// `floor(unix_secs / 900)`.
#[uniffi::export]
#[must_use]
pub fn epoch_of(unix_secs: u64) -> u64 {
    proto::epoch_of(unix_secs)
}

/// Menit dalam epoch, `0..=14`.
#[uniffi::export]
#[must_use]
pub fn minute_of(unix_secs: u64) -> u8 {
    proto::minute_of(unix_secs)
}

/// Rekaman observasi relay (27 byte di wire).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ObservationRecordFfi {
    pub beacon: Vec<u8>,
    pub rx_time: u32,
    pub rx_lat_e7: i32,
    pub rx_lon_e7: i32,
    pub rssi: i8,
    pub flags: u8,
}

impl TryFrom<&ObservationRecordFfi> for proto::ObservationRecord {
    type Error = GfcError;

    fn try_from(r: &ObservationRecordFfi) -> Result<Self, GfcError> {
        let record = proto::ObservationRecord {
            beacon: fixed::<{ proto::PACKET_LEN }>(&r.beacon)?,
            rx_time: r.rx_time,
            rx_lat_e7: r.rx_lat_e7,
            rx_lon_e7: r.rx_lon_e7,
            rssi: r.rssi,
            flags: r.flags,
        };
        record.validate()?;
        Ok(record)
    }
}

impl From<proto::ObservationRecord> for ObservationRecordFfi {
    fn from(r: proto::ObservationRecord) -> Self {
        Self {
            beacon: r.beacon.to_vec(),
            rx_time: r.rx_time,
            rx_lat_e7: r.rx_lat_e7,
            rx_lon_e7: r.rx_lon_e7,
            rssi: r.rssi,
            flags: r.flags,
        }
    }
}

/// Enkode rekaman observasi ke 27 byte.
///
/// # Errors
/// `invalid_length` (beacon bukan 13 byte) atau `coordinate_out_of_range`.
#[uniffi::export]
pub fn encode_observation(record: ObservationRecordFfi) -> Result<Vec<u8>, GfcError> {
    Ok(proto::ObservationRecord::try_from(&record)?
        .to_bytes()
        .to_vec())
}

/// Dekode rekaman observasi 27 byte menjadi struktur `ObservationRecordFfi`.
///
/// # Errors
/// `invalid_length` bila bukan 27 byte atau `coordinate_out_of_range`.
#[uniffi::export]
pub fn decode_observation(bytes: Vec<u8>) -> Result<ObservationRecordFfi, GfcError> {
    Ok(proto::ObservationRecord::parse(&bytes)?.into())
}

/// `observation_id = SHA-256(beacon || relay_device_id || rx_time)[..16]`
/// dipakai ponsel untuk memeriksa tanda terima Merkle sebelum menghapus bundel.
///
/// # Errors
/// `invalid_length` bila beacon bukan 13 byte atau `relay_device_id` bukan 16 byte.
#[uniffi::export]
pub fn observation_id(
    beacon: Vec<u8>,
    relay_device_id: Vec<u8>,
    rx_time: u32,
) -> Result<Vec<u8>, GfcError> {
    Ok(proto::observation_id(
        &fixed::<{ proto::PACKET_LEN }>(&beacon)?,
        &fixed::<16>(&relay_device_id)?,
        rx_time,
    )
    .to_vec())
}

/// Langkah 1 perakitan bundel relai: menghasilkan digest kanonik 32 byte untuk
/// ditandatangani oleh Android Keystore (ECDSA P-256 SHA-256).
///
/// # Errors
/// `invalid_length` bila `relay_device_id` bukan 16 byte atau `raw_records` kosong / bukan kelipatan 27 byte.
#[uniffi::export]
pub fn bundle_signing_payload(
    relay_device_id: Vec<u8>,
    batch_seq: u64,
    raw_records: Vec<u8>,
) -> Result<Vec<u8>, GfcError> {
    let dev_id = fixed::<16>(&relay_device_id)?;
    if raw_records.is_empty()
        || !raw_records
            .len()
            .is_multiple_of(proto::OBSERVATION_RECORD_LEN)
    {
        return Err(GfcError::InvalidInput {
            code: "invalid_records_length".to_owned(),
            detail: format!(
                "raw_records must be a non-empty multiple of {} bytes, got {}",
                proto::OBSERVATION_RECORD_LEN,
                raw_records.len()
            ),
        });
    }
    // Setiap rekaman 27 byte wajib lolos `ObservationRecord::parse` sebelum
    // digest dihitung, agar perangkat menolak bundel yang pasti akan ditolak
    // server (koordinat di luar rentang, dsb.) — bukan hanya panjang total.
    let (chunks, _) = raw_records.as_chunks::<{ proto::OBSERVATION_RECORD_LEN }>();
    for chunk in chunks {
        proto::ObservationRecord::parse(chunk)?;
    }
    Ok(compute_bundle_digest(&dev_id, batch_seq, &raw_records).to_vec())
}

/// Langkah 2 perakitan bundel relai: memvalidasi tanda tangan ASN.1 DER P-256 dari
/// Android Keystore terhadap `DeviceCert` sebelum bundel diunggah ke server.
///
/// # Errors
/// `bad_signature`, `invalid_length`, atau `invalid_json`.
#[uniffi::export]
pub fn verify_relay_bundle_signature(
    device_cert_json: String,
    batch_seq: u64,
    raw_records: Vec<u8>,
    asn1_der_signature: Vec<u8>,
) -> Result<Vec<u8>, GfcError> {
    let device_cert: DeviceCert =
        serde_json::from_str(&device_cert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid device_cert_json: {err}"),
        })?;
    let digest = bundle_signing_payload(device_cert.device_id.to_vec(), batch_seq, raw_records)?;
    device_cert.verify_device_signature(&digest, &asn1_der_signature)?;
    Ok(digest)
}

/// Memecah payload EWS 77 byte menjadi 7 fragmen BLE masing-masing 11 byte
/// untuk transmisi estafet antar-mule (store-and-forward).
///
/// # Errors
/// `invalid_length` bila payload bukan 77 byte.
#[uniffi::export]
pub fn split_ews_payload(payload: Vec<u8>) -> Result<Vec<Vec<u8>>, GfcError> {
    let fragments = proto::split_ews_payload(&payload)?;
    Ok(fragments.into_iter().map(|frag| frag.to_vec()).collect())
}

/// Merakit ulang 7 fragmen BLE masing-masing 11 byte menjadi payload EWS 77 byte
/// setelah diterima oleh ponsel dari estafet mule.
///
/// # Errors
/// `invalid_length` bila jumlah fragmen bukan 7 atau ada fragmen yang bukan 11 byte.
#[uniffi::export]
pub fn reassemble_ews_payload(fragments: Vec<Vec<u8>>) -> Result<Vec<u8>, GfcError> {
    let payload = proto::reassemble_ews_fragments(&fragments)?;
    Ok(payload.to_vec())
}

/// Hasil dekode payload EWS ringkas 77 byte setelah tanda tangan header terverifikasi.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EwsVerdictRecord {
    /// `LIVE` atau `SIMULASI` (ikut ditandatangani).
    pub mode: String,
    /// Kode gunung 3 byte ASCII huruf besar/angka.
    pub volcano_code: String,
    /// `SHA-256(SignedAlert::canonical_bytes())[..8]` yang diikat tanda tangan header.
    pub alert_ref: Vec<u8>,
}

/// Memverifikasi payload EWS ringkas 77 byte terhadap akar kepercayaan perangkat:
/// sertifikat wilayah harus berantai ke `TrustStore` (kunci akar terpin) dan tanda
/// tangan header Ed25519 (otoritas wilayah) harus sah.
///
/// # Errors
/// `invalid_length`, `bad_signature`, `expired`, `not_yet_valid`, atau `invalid_json`.
#[uniffi::export]
pub fn verify_ews_payload_ffi(
    store: &TrustStore,
    region_cert_json: String,
    payload: Vec<u8>,
    now_unix: u64,
) -> Result<EwsVerdictRecord, GfcError> {
    let region_cert: RegionKeyCert =
        serde_json::from_str(&region_cert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid region_cert_json: {err}"),
        })?;
    region_cert.verify(&store.root_public_key, now_unix)?;
    let payload = fixed::<EWS_COMPACT_PAYLOAD_LEN>(&payload)?;
    let header = verify_ews_payload(&payload, &region_cert.region_public_key)?;
    Ok(EwsVerdictRecord {
        mode: header.mode.as_str().to_owned(),
        volcano_code: String::from_utf8(header.volcano_code.to_vec()).map_err(|_| {
            GfcError::InvalidInput {
                code: "invalid_volcano_code".to_owned(),
                detail: "volcano_code is not ASCII".to_owned(),
            }
        })?,
        alert_ref: header.alert_ref.to_vec(),
    })
}

/// Menghitung `alert_ref = SHA-256(SignedAlert::canonical_bytes())[..8]` dari JSON
/// `SignedAlert`, memakai **implementasi Rust yang sama** dengan `ews_payload`.
/// Perangkat wajib memakai fungsi ini — bukan menyalin ulang encoding kanonik —
/// agar `alert_ref` identik byte-per-byte dengan yang ditandatangani server dan
/// bisa dipakai memetakan payload ringkas ke `SignedAlert` penuh di cache.
///
/// # Errors
/// `invalid_json` bila JSON tidak valid, atau `invalid_volcano_code`.
#[uniffi::export]
pub fn alert_compact_ref(signed_alert_json: String) -> Result<Vec<u8>, GfcError> {
    let alert: SignedAlert =
        serde_json::from_str(&signed_alert_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid signed_alert_json: {err}"),
        })?;
    Ok(alert.ews_compact_header()?.alert_ref.to_vec())
}

/// Isi tanda terima *custody transfer* yang sudah lolos verifikasi di perangkat.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VerifiedReceipt {
    /// Akar Merkle 32 byte dari `observation_id` yang diterima server.
    pub merkle_root: Vec<u8>,
    /// Jumlah rekaman yang diterima server.
    pub accepted_count: u32,
    /// Jumlah rekaman yang ditolak (tercatat di server, tidak perlu dikirim ulang).
    pub rejected_count: u32,
    /// Waktu server saat tanda terima ditandatangani (unix detik).
    pub server_time: u64,
}

/// Memverifikasi `CustodyReceipt` dari `POST /api/v1/gfc/bundles` sebelum ponsel
/// menghapus bundelnya (CLAUDE.md §6.3): tanda tangan Ed25519 server harus sah,
/// dan tanda terima harus untuk perangkat ini dan batch yang persis sama
/// (`batch_digest` = keluaran [`bundle_signing_payload`] yang ditandatangani relay).
///
/// `server_public_key` adalah `signer_public_key_hex` dari `/sync`.
///
/// # Errors
/// `invalid_json`, `invalid_length`, `bad_signature`, atau `receipt_mismatch`
/// bila tanda terima sah tetapi untuk perangkat atau batch lain.
#[uniffi::export]
pub fn verify_custody_receipt(
    receipt_json: String,
    server_public_key: Vec<u8>,
    relay_device_id: Vec<u8>,
    batch_digest: Vec<u8>,
) -> Result<VerifiedReceipt, GfcError> {
    let receipt: CustodyReceipt =
        serde_json::from_str(&receipt_json).map_err(|err| GfcError::InvalidInput {
            code: "invalid_json".to_owned(),
            detail: format!("invalid receipt_json: {err}"),
        })?;
    let server_key: [u8; ED25519_KEY_LEN] = fixed(&server_public_key)?;
    let device_id: [u8; 16] = fixed(&relay_device_id)?;
    let digest: [u8; 32] = fixed(&batch_digest)?;

    receipt.verify(&server_key)?;
    if receipt.relay_device_id != device_id || receipt.batch_digest != digest {
        return Err(GfcError::Trust {
            code: "receipt_mismatch".to_owned(),
            detail: "receipt is for another device or batch".to_owned(),
        });
    }
    Ok(VerifiedReceipt {
        merkle_root: receipt.merkle_root.to_vec(),
        accepted_count: receipt.accepted_count,
        rejected_count: receipt.rejected_count,
        server_time: receipt.server_time,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gfc_trust::alert::UnsignedAlert;
    use gfc_trust::cert::{Ed25519Signer, P256TestSigner};

    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn golden_vectors_through_ffi_api() {
        let doc: serde_json::Value =
            serde_json::from_str(include_str!("../../gfc-protocol/tests/vectors.json")).unwrap();
        for v in doc["vectors"].as_array().unwrap() {
            let keys = TripBeaconKeys::from_trip_key(unhex(v["k_trip"].as_str().unwrap())).unwrap();
            let f = &v["fields"];
            let fields = BeaconFieldsRecord {
                seg_no: u16::try_from(f["seg_no"].as_u64().unwrap()).unwrap(),
                offset: u8::try_from(f["offset"].as_u64().unwrap()).unwrap(),
                sos: f["sos"].as_bool().unwrap(),
                moving: f["moving"].as_bool().unwrap(),
                off_trail: f["off_trail"].as_bool().unwrap(),
                alert_ack: f["alert_ack"].as_bool().unwrap(),
                battery_level: u8::try_from(f["battery_level"].as_u64().unwrap()).unwrap(),
                minute: u8::try_from(f["minute"].as_u64().unwrap()).unwrap(),
            };
            let epoch: u64 = v["epoch"].as_str().unwrap().parse().unwrap();
            let packet = unhex(v["packet"].as_str().unwrap());
            assert_eq!(keys.encode(epoch, fields).unwrap(), packet);
            assert_eq!(keys.decode_verify(epoch, packet).unwrap(), fields);
            assert_eq!(
                format!("{:08x}", keys.pseudonym(epoch)),
                v["pid"].as_str().unwrap()
            );
        }
        for n in doc["negative"].as_array().unwrap() {
            let keys = TripBeaconKeys::from_raw_keys(
                unhex(n["k_id"].as_str().unwrap()),
                unhex(n["k_enc"].as_str().unwrap()),
                unhex(n["k_mac"].as_str().unwrap()),
            )
            .unwrap();
            let epoch: u64 = n["epoch"].as_str().unwrap().parse().unwrap();
            match keys.decode_verify(epoch, unhex(n["packet"].as_str().unwrap())) {
                Err(GfcError::Protocol { code, .. }) => {
                    assert_eq!(code, n["error"].as_str().unwrap())
                }
                Ok(_) => panic!("negative vector accepted: {}", n["name"]),
                Err(other) => panic!("unexpected error variant: {other}"),
            }
        }
    }

    #[test]
    fn trust_store_enforces_monotonic_revocation_and_verifies_device_chain() {
        let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
        let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();
        let region_cert = RegionKeyCert::issue(
            &root,
            "tn-semeru",
            region.public_key(),
            1_000,
            9_000_000_000,
        )
        .unwrap();

        let p256 = P256TestSigner::generate().unwrap();
        let dev_id = [0xA1; 16];
        let device_cert = DeviceCert::issue(
            &region,
            dev_id,
            "tn-semeru",
            p256.public_key_bytes(),
            1_000,
            9_000_000_000,
        )
        .unwrap();

        let store = TrustStore::new(root.public_key().to_vec()).unwrap();
        let rev_v1 =
            RevocationList::issue(&root, 1, 1_500, BTreeSet::new(), BTreeSet::new()).unwrap();
        assert_eq!(
            store
                .apply_revocation_list_json(serde_json::to_string(&rev_v1).unwrap())
                .unwrap(),
            1
        );

        // Downgrade ke seq_no 1 ditolak
        let err = store
            .apply_revocation_list_json(serde_json::to_string(&rev_v1).unwrap())
            .err()
            .unwrap();
        assert!(matches!(err, GfcError::Trust { ref code, .. } if code == "downgrade"));

        // Verifikasi rantai sertifikat sukses sebelum dicabut
        let verified_id = verify_device_chain(
            &store,
            serde_json::to_string(&region_cert).unwrap(),
            serde_json::to_string(&device_cert).unwrap(),
            2_000,
        )
        .unwrap();
        assert_eq!(verified_id, dev_id);

        // Cabut dev_id pada seq_no 2 -> verify_device_chain wajib menolak sebagai revoked
        let rev_v2 =
            RevocationList::issue(&root, 2, 2_100, BTreeSet::from([dev_id]), BTreeSet::new())
                .unwrap();
        assert_eq!(
            store
                .apply_revocation_list_json(serde_json::to_string(&rev_v2).unwrap())
                .unwrap(),
            2
        );
        let revoked_err = verify_device_chain(
            &store,
            serde_json::to_string(&region_cert).unwrap(),
            serde_json::to_string(&device_cert).unwrap(),
            2_200,
        )
        .err()
        .unwrap();
        assert!(matches!(revoked_err, GfcError::Trust { ref code, .. } if code == "revoked"));
    }

    #[test]
    fn signed_alert_ffi_verifies_verbatim_skew_and_mode_isolation() {
        let authority = Ed25519Signer::from_seed([0x33; 32]).unwrap();
        let rec_text = "Masyarakat tidak diperbolehkan memasuki radius 3 km dari Kawah Verbeek.";
        let draft = UnsignedAlert {
            alert_id: "alert-mar-ffi-01".to_owned(),
            mode: AlertMode::Live,
            source: "MAGMA Indonesia, PVMBG".to_owned(),
            volcano_code: "MAR".to_owned(),
            level_text: "Level III (Siaga)".to_owned(),
            recommendation_text: rec_text.to_owned(),
            magma_published_at: 1_796_860_000,
            gfc_fetched_at: 1_796_860_005,
            gfc_signed_at: 1_796_860_010,
            ttl_secs: 600,
            zone_ref: "marapi-3km".to_owned(),
        };
        let signed = SignedAlert::sign(&authority, draft).unwrap();
        let signed_json = serde_json::to_string(&signed).unwrap();

        // Validasi sukses dengan toleransi skew
        let verdict = verify_signed_alert(
            authority.public_key().to_vec(),
            signed_json.clone(),
            1_796_860_620,
            "LIVE".to_owned(),
            30,
        )
        .unwrap();
        assert_eq!(verdict.recommendation_text, rec_text);
        assert_eq!(verdict.mode, "LIVE");

        // Tertukar LIVE vs SIMULASI -> mode_mismatch
        let mode_err = verify_signed_alert(
            authority.public_key().to_vec(),
            signed_json.clone(),
            1_796_860_300,
            "SIMULASI".to_owned(),
            0,
        )
        .err()
        .unwrap();
        assert!(matches!(mode_err, GfcError::Trust { ref code, .. } if code == "mode_mismatch"));

        // Teks diubah 1 byte -> bad_signature
        let tampered_json = signed_json.replace("Kawah Verbeek.", "Kawah Verbeek!");
        let sig_err = verify_signed_alert(
            authority.public_key().to_vec(),
            tampered_json,
            1_796_860_300,
            "LIVE".to_owned(),
            0,
        )
        .err()
        .unwrap();
        assert!(matches!(sig_err, GfcError::Trust { ref code, .. } if code == "bad_signature"));
    }

    #[test]
    fn ews_payload_verifies_against_trust_store_and_alert_ref_matches() {
        let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
        let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();
        let region_cert = RegionKeyCert::issue(
            &root,
            "tn-semeru",
            region.public_key(),
            1_000,
            9_000_000_000,
        )
        .unwrap();

        let draft = UnsignedAlert {
            alert_id: "alert-mar-ews-01".to_owned(),
            mode: AlertMode::Live,
            source: "MAGMA Indonesia, PVMBG".to_owned(),
            volcano_code: "MAR".to_owned(),
            level_text: "Level III (Siaga)".to_owned(),
            recommendation_text: "Radius 3 km dari Kawah Verbeek.".to_owned(),
            magma_published_at: 1_796_860_000,
            gfc_fetched_at: 1_796_860_005,
            gfc_signed_at: 1_796_860_010,
            ttl_secs: 900,
            zone_ref: "marapi-3km".to_owned(),
        };
        let signed = SignedAlert::sign(&region, draft).unwrap();
        let payload = signed.ews_payload(&region).unwrap();
        assert_eq!(payload.len(), EWS_COMPACT_PAYLOAD_LEN);

        let store = TrustStore::new(root.public_key().to_vec()).unwrap();
        let verdict = verify_ews_payload_ffi(
            &store,
            serde_json::to_string(&region_cert).unwrap(),
            payload.to_vec(),
            2_000,
        )
        .unwrap();
        assert_eq!(verdict.mode, "LIVE");
        assert_eq!(verdict.volcano_code, "MAR");

        // alert_compact_ref identik dengan alert_ref di header yang ditandatangani.
        let signed_json = serde_json::to_string(&signed).unwrap();
        assert_eq!(
            alert_compact_ref(signed_json.clone()).unwrap(),
            verdict.alert_ref
        );

        // Byte mode diubah -> tanda tangan header putus.
        let mut tampered = payload;
        tampered[1] = 0x02; // tag SIMULASI
        let err = verify_ews_payload_ffi(
            &store,
            serde_json::to_string(&region_cert).unwrap(),
            tampered.to_vec(),
            2_000,
        )
        .err()
        .unwrap();
        assert!(matches!(err, GfcError::Trust { ref code, .. } if code == "bad_signature"));

        // Kunci wilayah lain (bukan yang disertifikasi root) ditolak.
        let other_region = Ed25519Signer::from_seed([0x33; 32]).unwrap();
        let other_cert = RegionKeyCert::issue(
            &root,
            "tn-other",
            other_region.public_key(),
            1_000,
            9_000_000_000,
        )
        .unwrap();
        let err2 = verify_ews_payload_ffi(
            &store,
            serde_json::to_string(&other_cert).unwrap(),
            payload.to_vec(),
            2_000,
        )
        .err()
        .unwrap();
        assert!(matches!(err2, GfcError::Trust { ref code, .. } if code == "bad_signature"));
        let _ = signed_json;
    }

    #[test]
    fn bundle_signing_payload_rejects_record_with_out_of_range_coordinate() {
        // 27 byte dengan rx_lat_e7 di luar ±90e7 -> ObservationRecord::parse menolak.
        let mut raw = vec![0u8; 27];
        raw[0] = 0x01;
        // rx_time (4) + rx_lat_e7 (4, big-endian) di offset 13..21
        raw[13..17].copy_from_slice(&1_796_860_100u32.to_be_bytes());
        raw[17..21].copy_from_slice(&900_000_001i32.to_be_bytes());
        let err = bundle_signing_payload(vec![0xD9; 16], 1, raw)
            .err()
            .unwrap();
        assert!(matches!(err, GfcError::Protocol { .. }));
    }

    #[test]
    fn observation_roundtrip_and_two_step_relay_bundle_signing() {
        let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
        let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();
        let p256 = P256TestSigner::generate().unwrap();
        let relay_id = [0xD9; 16];
        let device_cert = DeviceCert::issue(
            &region,
            relay_id,
            "tn-semeru",
            p256.public_key_bytes(),
            1_000,
            9_000_000_000,
        )
        .unwrap();
        let _ = root;

        let k_trip = derive_trip_key(vec![0x42; 16], vec![0x99; 16]).unwrap();
        let keys = TripBeaconKeys::from_trip_key(k_trip).unwrap();
        let fields = BeaconFieldsRecord {
            seg_no: 7,
            offset: 12,
            sos: false,
            moving: true,
            off_trail: false,
            alert_ack: false,
            battery_level: 6,
            minute: 3,
        };
        let beacon = keys.encode(100, fields).unwrap();
        let ad = build_ble_manufacturer_ad(beacon.clone()).unwrap();
        assert_eq!(parse_ble_manufacturer_ad(ad).unwrap(), beacon);

        let rec = ObservationRecordFfi {
            beacon,
            rx_time: 1_796_860_100,
            rx_lat_e7: -81_077_000,
            rx_lon_e7: 1_129_220_000,
            rssi: -68,
            flags: 0,
        };
        let raw_27 = encode_observation(rec.clone()).unwrap();
        assert_eq!(raw_27.len(), 27);
        assert_eq!(decode_observation(raw_27.clone()).unwrap(), rec);

        // Langkah 1: hitung digest untuk Keystore
        let digest = bundle_signing_payload(relay_id.to_vec(), 1, raw_27.clone()).unwrap();
        assert_eq!(digest.len(), 32);

        // Langkah 2: validasi signature P-256 sebelum kirim ke server
        let der_sig = p256.sign(&digest).unwrap();
        let verified_digest = verify_relay_bundle_signature(
            serde_json::to_string(&device_cert).unwrap(),
            1,
            raw_27,
            der_sig,
        )
        .unwrap();
        assert_eq!(verified_digest, digest);
    }

    fn signed_receipt(server: &Ed25519Signer) -> (CustodyReceipt, [u8; 16], [u8; 32]) {
        let device_id = [0xD1; 16];
        let digest = [0x5A; 32];
        let ids = [[0x01; gfc_protocol::ID_LEN], [0x02; gfc_protocol::ID_LEN]];
        let receipt =
            CustodyReceipt::issue(server, device_id, digest, &ids, 1, 1_797_000_000).unwrap();
        (receipt, device_id, digest)
    }

    #[test]
    fn custody_receipt_verifies_only_for_this_device_and_batch() {
        let server = Ed25519Signer::from_seed([0x33; 32]).unwrap();
        let (receipt, device_id, digest) = signed_receipt(&server);
        let json = serde_json::to_string(&receipt).unwrap();
        let key = server.public_key().to_vec();

        let ok = verify_custody_receipt(
            json.clone(),
            key.clone(),
            device_id.to_vec(),
            digest.to_vec(),
        )
        .unwrap();
        assert_eq!(ok.merkle_root, receipt.merkle_root.to_vec());
        assert_eq!((ok.accepted_count, ok.rejected_count), (2, 1));
        assert_eq!(ok.server_time, 1_797_000_000);

        let other_batch = verify_custody_receipt(
            json.clone(),
            key.clone(),
            device_id.to_vec(),
            vec![0x5B; 32],
        );
        assert!(
            matches!(other_batch, Err(GfcError::Trust { ref code, .. }) if code == "receipt_mismatch")
        );
        let other_device = verify_custody_receipt(json, key, vec![0xD2; 16], digest.to_vec());
        assert!(
            matches!(other_device, Err(GfcError::Trust { ref code, .. }) if code == "receipt_mismatch")
        );
    }

    #[test]
    fn custody_receipt_rejects_a_forged_or_edited_receipt() {
        let server = Ed25519Signer::from_seed([0x33; 32]).unwrap();
        let attacker = Ed25519Signer::from_seed([0x44; 32]).unwrap();
        let (receipt, device_id, digest) = signed_receipt(&server);

        let forged = signed_receipt(&attacker).0;
        let result = verify_custody_receipt(
            serde_json::to_string(&forged).unwrap(),
            server.public_key().to_vec(),
            device_id.to_vec(),
            digest.to_vec(),
        );
        assert!(matches!(result, Err(GfcError::Trust { ref code, .. }) if code == "bad_signature"));

        let mut edited = receipt;
        edited.accepted_count += 1;
        let result = verify_custody_receipt(
            serde_json::to_string(&edited).unwrap(),
            server.public_key().to_vec(),
            device_id.to_vec(),
            digest.to_vec(),
        );
        assert!(matches!(result, Err(GfcError::Trust { ref code, .. }) if code == "bad_signature"));

        let bad_json = verify_custody_receipt(
            "{}".to_owned(),
            server.public_key().to_vec(),
            device_id.to_vec(),
            digest.to_vec(),
        );
        assert!(
            matches!(bad_json, Err(GfcError::InvalidInput { ref code, .. }) if code == "invalid_json")
        );
    }
}
