//! Tipe & fungsi yang diekspos ke Kotlin. Semua logika ada di `gfc-protocol`;
//! modul ini hanya mengonversi tipe di batas FFI dan memvalidasi panjang input.

use std::sync::Arc;

use gfc_protocol as proto;
use zeroize::Zeroizing;

/// Kesalahan yang terlihat di Kotlin. `code` = kode stabil dari
/// [`proto::ProtocolError::code`] (sama dengan `error` di `vectors.json`).
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum GfcError {
    /// Beacon/rekaman ditolak oleh `gfc-protocol`.
    #[error("{code}: {message}")]
    Protocol {
        /// Kode stabil snake_case.
        code: String,
        /// Pesan untuk log developer (bukan untuk UI).
        message: String,
    },
}

impl From<proto::ProtocolError> for GfcError {
    fn from(err: proto::ProtocolError) -> Self {
        Self::Protocol {
            code: err.code().to_owned(),
            message: err.to_string(),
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

/// `observation_id = SHA-256(beacon Ã¢â‚¬â€“ relay_device_id Ã¢â‚¬â€“ rx_time)[..16]`
/// Ã¢â‚¬â€ dipakai ponsel untuk memeriksa tanda terima Merkle sebelum menghapus bundel.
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

/// Memecah payload EWS 77 byte menjadi 7 fragmen BLE masing-masing 11 byte
/// untuk transmisi estafet antar-mule (store-and-forward).
///
/// # Errors
/// invalid_length bila payload bukan 77 byte.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    /// The Kotlin test will do exactly this through the generated bindings.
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
            }
        }
    }

    #[test]
    fn length_errors_are_reported_not_panicked() {
        let err = TripBeaconKeys::from_trip_key(vec![0; 31]).err().unwrap();
        assert!(matches!(err, GfcError::Protocol { ref code, .. } if code == "invalid_length"));
        assert!(observation_id(vec![0; 12], vec![0; 16], 0).is_err());
        let record = ObservationRecordFfi {
            beacon: vec![0; 13],
            rx_time: 1,
            rx_lat_e7: 0,
            rx_lon_e7: 1_800_000_001,
            rssi: -70,
            flags: 0,
        };
        assert!(encode_observation(record).is_err());
        let ews_err = split_ews_payload(vec![0; 76]).err().unwrap();
        assert!(matches!(ews_err, GfcError::Protocol { ref code, .. } if code == "invalid_length"));
        let frags = split_ews_payload((0u8..77).collect()).unwrap();
        assert_eq!(frags.len(), 7);
        assert!(frags.iter().all(|f| f.len() == 11));
        let original: Vec<u8> = (0u8..77).collect();
        assert_eq!(reassemble_ews_payload(frags.clone()).unwrap(), original);
        let mut short_frags = frags.clone();
        short_frags.pop();
        assert!(matches!(
            reassemble_ews_payload(short_frags).err().unwrap(),
            GfcError::Protocol { ref code, .. } if code == "invalid_length"
        ));
        let mut bad_item_frags = frags;
        bad_item_frags[2].pop();
        assert!(matches!(
            reassemble_ews_payload(bad_item_frags).err().unwrap(),
            GfcError::Protocol { ref code, .. } if code == "invalid_length"
        ));
    }
}
