//! Ingest batch observasi relay (`POST /api/v1/bundles`).
//!
//! Rencana (CLAUDE.md ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.1, ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.3), urutan "murah dulu, mahal belakangan":
//! 1. Batas ukuran body (256 KB) dan validasi panjang rekaman (27 byte).
//! 2. Verifikasi tanda tangan ECDSA P-256 perangkat relay atas hash batch.
//! 3. Per rekaman: `pid` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ `(trip, epoch)` dari tabel precompute untuk
//!    jendela epoch relay ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â± 1 (`gfc_protocol::epoch_window`).
//! 4. `gfc_protocol::decode_verify` (MAC constant-time).
//! 5. Tolak duplikat `(pid, epoch, minute)` dan yang tidak wajar (jarak GPS
//!    relay ke posisi klaim > jangkauan BLE; kecepatan mustahil).
//! 6. Tulis ke tabel append-only + perbarui `presence_current`.
//!
//! Unggahan idempoten: ID deterministik (`gfc_protocol::observation_id`).
//!
//! Migrasi dari `backend-rust/src/network/bundle_ingest.rs` (file lama kosong).

//! Ingest batch observasi relay (`POST /api/v1/bundles`) dengan urutan validasi
//! "murah dulu, mahal belakangan" (CLAUDE.md ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.1, ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.3).

use std::collections::{HashMap, HashSet};

use gfc_protocol::{
    BeaconFields, BeaconKeys, ID_LEN, OBSERVATION_RECORD_LEN, ObservationRecord, VERSION_V1,
    beacon_unix_secs, decode_verify, epoch_window, parse_header, pseudonym,
};
use gfc_trust::cert::{DeviceCert, ED25519_KEY_LEN, Ed25519Signer, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::LedgerError;
use crate::raw_cache::{RawPacketCacheStatus, RawPacketHashCache};
use crate::receipt::CustodyReceipt;
use crate::reject::RejectReason;

/// Batas ukuran body bundel observasi (256 KB).
pub const MAX_BUNDLE_BYTES: usize = 256 * 1024;

/// Radius jendela epoch di sekitar `rx_time` relay (`epoch(rx) ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â± 1`).
pub const EPOCH_WINDOW_RADIUS: u64 = 1;

/// Toleransi maksimum jam relay mendahului jam server (detik).
pub const MAX_FUTURE_SKEW_SECS: u64 = 300;

/// Batas jarak maksimum antara GPS relay dan titik klaim jalur untuk BLE (meter).
pub const DEFAULT_MAX_BLE_RANGE_METERS: f64 = 500.0;

/// Batas kecepatan perpindahan maksimum pendaki antar observasi (m/s ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â°Ãƒâ€¹Ã¢â‚¬Â  54 km/jam).
pub const DEFAULT_MAX_MOVEMENT_SPEED_MPS: f64 = 15.0;

/// Koordinat geografis dalam satuan `1e-7` derajat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoPointE7 {
    pub lat_e7: i32,
    pub lon_e7: i32,
}

/// Pemeta titik jalur `(seg_no, offset)` ke koordinat GPS untuk pemeriksaan kewajaran.
pub trait TrailLocator {
    fn locate(&self, trip_id: &[u8; 16], seg_no: u16, offset: u8) -> Option<GeoPointE7>;
}

/// Implementasi default ketika tabel geometri jalur belum dimuat.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTrailLocator;

impl TrailLocator for NoopTrailLocator {
    fn locate(&self, _trip_id: &[u8; 16], _seg_no: u16, _offset: u8) -> Option<GeoPointE7> {
        None
    }
}

/// Kandidat perjalanan yang cocok dengan cleartext `pid` pada jendela epoch.
#[derive(Debug, Clone)]
pub struct TripCandidate {
    pub trip_id: [u8; 16],
    pub epoch: u64,
    pub keys: BeaconKeys,
}

/// Tabel indeks precompute `pid -> (trip_id, epoch, BeaconKeys)` di memori.
#[derive(Debug, Default, Clone)]
pub struct TripIndex {
    by_pid: HashMap<u32, Vec<TripCandidate>>,
}

impl TripIndex {
    #[must_use]
    pub fn new() -> Self {
        Self {
            by_pid: HashMap::new(),
        }
    }

    /// Mendaftarkan perjalanan untuk rentang epoch inklusif `[start_epoch..=end_epoch]`.
    pub fn register_trip_epochs(
        &mut self,
        trip_id: [u8; 16],
        keys: &BeaconKeys,
        start_epoch: u64,
        end_epoch: u64,
    ) {
        for epoch in start_epoch..=end_epoch {
            let pid = pseudonym(keys, epoch);
            self.by_pid.entry(pid).or_default().push(TripCandidate {
                trip_id,
                epoch,
                keys: keys.clone(),
            });
        }
    }

    /// Mengembalikan semua kandidat trip untuk `pid` yang berada dalam `window`.
    #[must_use]
    pub fn lookup_in_window(
        &self,
        pid: u32,
        window: &core::ops::RangeInclusive<u64>,
    ) -> Vec<&TripCandidate> {
        self.by_pid
            .get(&pid)
            .map(|list| {
                list.iter()
                    .filter(|cand| window.contains(&cand.epoch))
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Permintaan unggah bundel observasi dari perangkat relay (`POST /api/v1/bundles`).
#[derive(Debug, Clone)]
pub struct BundleUpload<'a> {
    pub relay_cert: &'a DeviceCert,
    pub batch_seq: u64,
    pub raw_records: &'a [u8],
    pub relay_signature: &'a [u8],
}

/// Menghitung digest kanonik bundel yang ditandatangani ECDSA P-256 oleh relay.
#[must_use]
pub fn compute_bundle_digest(
    relay_device_id: &[u8; 16],
    batch_seq: u64,
    raw_records: &[u8],
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC/v1/relay-bundle");
    h.update(relay_device_id);
    h.update(batch_seq.to_be_bytes());
    let len = u32::try_from(raw_records.len()).unwrap_or(u32::MAX);
    h.update(len.to_be_bytes());
    h.update(raw_records);
    let out = h.finalize();
    let mut digest = [0u8; 32];
    digest.copy_from_slice(out.as_ref());
    digest
}

/// Entri *append-only* pada tabel `observations` untuk rekaman yang diterima.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptedObservation {
    pub observation_id: [u8; ID_LEN],
    pub beacon_id: [u8; ID_LEN],
    /// Raw 27-byte observation record exactly as received, retained for persistence.
    pub raw_record: [u8; 27],
    pub status_bits: u8,
    pub trip_id: [u8; 16],
    pub relay_device_id: [u8; 16],
    pub epoch: u64,
    pub minute: u8,
    pub beacon_unix_secs: u64,
    pub rx_time: u32,
    pub rx_lat_e7: i32,
    pub rx_lon_e7: i32,
    pub rssi: i8,
    pub seg_no: u16,
    pub offset: u8,
    pub sos: bool,
    pub moving: bool,
    pub off_trail: bool,
    pub alert_ack: bool,
    pub battery_level: u8,
}

/// Status kehadiran terakhir yang terverifikasi pada tabel `presence_current`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceState {
    pub trip_id: [u8; 16],
    pub last_beacon_unix_secs: u64,
    pub last_rx_time: u32,
    pub last_relay_device_id: [u8; 16],
    pub seg_no: u16,
    pub offset: u8,
    pub sos: bool,
    pub moving: bool,
    pub off_trail: bool,
    pub alert_ack: bool,
    pub battery_level: u8,
    pub anchor_point: GeoPointE7,
}

/// Catatan penolakan satu rekaman observasi untuk audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectedObservation {
    pub record_index: usize,
    pub observation_id: Option<[u8; ID_LEN]>,
    pub reason: RejectReason,
}

/// Ringkasan hasil pemrosesan satu bundel lengkap dengan `CustodyReceipt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleIngestResult {
    pub accepted_ids: Vec<[u8; ID_LEN]>,
    pub newly_inserted: usize,
    pub idempotent_replays: usize,
    pub rejected: Vec<RejectedObservation>,
    pub receipt: CustodyReceipt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeenOutcome {
    Accepted,
    Rejected(RejectReason),
}

/// State ledger kehadiran in-memory (append-only log + deduplikasi + `presence_current`).
#[derive(Debug, Clone)]
pub struct PresenceLedger {
    max_ble_range_meters: f64,
    max_movement_speed_mps: f64,
    observations: Vec<AcceptedObservation>,
    raw_cache: RawPacketHashCache,
    presence_current: HashMap<[u8; 16], PresenceState>,
    seen_observation_ids: HashMap<[u8; ID_LEN], SeenOutcome>,
    seen_trip_slots: HashSet<([u8; 16], u64, u8)>,
    reject_counters: HashMap<RejectReason, u64>,
}

impl Default for PresenceLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl PresenceLedger {
    #[must_use]
    pub fn new() -> Self {
        Self {
            max_ble_range_meters: DEFAULT_MAX_BLE_RANGE_METERS,
            max_movement_speed_mps: DEFAULT_MAX_MOVEMENT_SPEED_MPS,
            observations: Vec::new(),
            raw_cache: RawPacketHashCache::new(65_536, 120),
            presence_current: HashMap::new(),
            seen_observation_ids: HashMap::new(),
            seen_trip_slots: HashSet::new(),
            reject_counters: HashMap::new(),
        }
    }

    #[must_use]
    pub const fn with_plausibility_limits(
        mut self,
        max_ble_range_meters: f64,
        max_movement_speed_mps: f64,
    ) -> Self {
        self.max_ble_range_meters = max_ble_range_meters;
        self.max_movement_speed_mps = max_movement_speed_mps;
        self
    }

    #[must_use]
    pub fn observations(&self) -> &[AcceptedObservation] {
        &self.observations
    }

    #[must_use]
    pub fn presence_for_trip(&self, trip_id: &[u8; 16]) -> Option<&PresenceState> {
        self.presence_current.get(trip_id)
    }

    #[must_use]
    pub fn reject_count(&self, reason: RejectReason) -> u64 {
        self.reject_counters.get(&reason).copied().unwrap_or(0)
    }

    /// Memproses satu bundel observasi dari relay dan mengembalikan tanda terima Merkle.
    ///
    /// # Errors
    /// Mengembalikan [`LedgerError`] apabila ukuran bundel melebihi 256 KB, panjang
    /// payload bukan kelipatan 27 byte, sertifikat/tanda tangan relay tidak sah,
    /// atau perangkat relay telah dicabut.
    #[expect(
        clippy::too_many_arguments,
        reason = "memisahkan akar kepercayaan, revokasi, indeks perjalanan, dan penandatangan tanda terima secara eksplisit"
    )]
    pub fn ingest_bundle<L: TrailLocator>(
        &mut self,
        upload: &BundleUpload<'_>,
        root_public_key: &[u8; ED25519_KEY_LEN],
        region_cert: &RegionKeyCert,
        revocations: &RevocationList,
        trip_index: &TripIndex,
        trail_locator: &L,
        receipt_signer: &Ed25519Signer,
        server_now_unix: u64,
    ) -> Result<BundleIngestResult, LedgerError> {
        // 1. Batas ukuran body (256 KB) dan validasi panjang kelipatan 27 byte.
        if upload.raw_records.len() > MAX_BUNDLE_BYTES {
            return Err(LedgerError::BundleTooLarge {
                max: MAX_BUNDLE_BYTES,
                actual: upload.raw_records.len(),
            });
        }
        let (chunks, remainder) = upload.raw_records.as_chunks::<OBSERVATION_RECORD_LEN>();
        if !remainder.is_empty() {
            return Err(LedgerError::InvalidPayloadLength {
                actual: upload.raw_records.len(),
            });
        }

        // 2. Verifikasi rantai sertifikat relay, revokasi relay, dan tanda tangan batch ECDSA P-256.
        upload
            .relay_cert
            .verify_chain(root_public_key, region_cert, server_now_unix)?;
        if revocations.is_device_revoked(&upload.relay_cert.device_id) {
            return Err(LedgerError::RelayRevoked);
        }

        let batch_digest = compute_bundle_digest(
            &upload.relay_cert.device_id,
            upload.batch_seq,
            upload.raw_records,
        );
        upload
            .relay_cert
            .verify_device_signature(&batch_digest, upload.relay_signature)?;

        let mut accepted_ids = Vec::with_capacity(chunks.len());
        let mut newly_inserted = 0usize;
        let mut idempotent_replays = 0usize;
        let mut rejected = Vec::new();

        // 3..6. Proses setiap rekaman 27 byte (murah dulu, mahal belakangan).
        for (record_index, chunk) in chunks.iter().enumerate() {
            let raw_duplicate = self.raw_cache.check_and_insert(chunk, server_now_unix)
                == RawPacketCacheStatus::DuplicateHit;
            let Ok(record) = ObservationRecord::parse(chunk) else {
                self.record_rejection(record_index, None, RejectReason::Implausible, &mut rejected);
                continue;
            };

            let obs_id = record.observation_id(&upload.relay_cert.device_id);

            // Unggahan ulang idempoten untuk observation_id yang persis sama.
            if let Some(previous) = self.seen_observation_ids.get(&obs_id).copied() {
                match previous {
                    SeenOutcome::Accepted => {
                        accepted_ids.push(obs_id);
                        idempotent_replays += 1;
                    }
                    SeenOutcome::Rejected(reason) => {
                        rejected.push(RejectedObservation {
                            record_index,
                            observation_id: Some(obs_id),
                            reason,
                        });
                    }
                }
                continue;
            }

            if raw_duplicate {
                continue;
            }

            let outcome = self.evaluate_single_record(
                &record,
                obs_id,
                &upload.relay_cert.device_id,
                revocations,
                trip_index,
                trail_locator,
                server_now_unix,
            );

            match outcome {
                Ok(accepted) => {
                    self.commit_accepted(accepted);
                    accepted_ids.push(obs_id);
                    newly_inserted += 1;
                }
                Err(reason) => {
                    self.seen_observation_ids
                        .insert(obs_id, SeenOutcome::Rejected(reason));
                    self.record_rejection(record_index, Some(obs_id), reason, &mut rejected);
                }
            }
        }

        let rejected_count = u32::try_from(rejected.len()).unwrap_or(u32::MAX);
        let receipt = CustodyReceipt::issue(
            receipt_signer,
            upload.relay_cert.device_id,
            batch_digest,
            &accepted_ids,
            rejected_count,
            server_now_unix,
        )?;

        Ok(BundleIngestResult {
            accepted_ids,
            newly_inserted,
            idempotent_replays,
            rejected,
            receipt,
        })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "memisahkan konteks record, indeks trip, locator jalur, dan waktu server"
    )]
    fn evaluate_single_record<L: TrailLocator>(
        &self,
        record: &ObservationRecord,
        obs_id: [u8; ID_LEN],
        relay_device_id: &[u8; 16],
        revocations: &RevocationList,
        trip_index: &TripIndex,
        trail_locator: &L,
        server_now_unix: u64,
    ) -> Result<AcceptedObservation, RejectReason> {
        let header = parse_header(&record.beacon);
        if header.version != VERSION_V1 {
            return Err(RejectReason::BadMac);
        }

        let rx_unix = u64::from(record.rx_time);
        if rx_unix > server_now_unix.saturating_add(MAX_FUTURE_SKEW_SECS) {
            return Err(RejectReason::OutOfWindow);
        }

        let window = epoch_window(rx_unix, EPOCH_WINDOW_RADIUS);
        let candidates = trip_index.lookup_in_window(header.pid, &window);
        if candidates.is_empty() {
            return Err(RejectReason::OutOfWindow);
        }

        // Cari kandidat dengan MAC valid (melindungi dari tabrakan 32-bit pid).
        let mut matched: Option<(&TripCandidate, BeaconFields)> = None;
        let mut saw_revoked_candidate = false;

        for cand in candidates {
            if revocations.is_trip_revoked(&cand.trip_id) {
                saw_revoked_candidate = true;
                continue;
            }
            if let Ok(fields) = decode_verify(&cand.keys, cand.epoch, &record.beacon) {
                matched = Some((cand, fields));
                break;
            }
        }

        let Some((cand, fields)) = matched else {
            return Err(if saw_revoked_candidate {
                RejectReason::Revoked
            } else {
                RejectReason::BadMac
            });
        };

        // Cek duplikat slot (trip_id, epoch, minute) -> Replay.
        let slot_key = (cand.trip_id, cand.epoch, fields.minute());
        if self.seen_trip_slots.contains(&slot_key) {
            return Err(RejectReason::Replay);
        }

        // Cek kewajaran fisik (Implausible): jarak BLE ke titik jalur & kecepatan gerak.
        let relay_point = GeoPointE7 {
            lat_e7: record.rx_lat_e7,
            lon_e7: record.rx_lon_e7,
        };
        let claim_point = trail_locator
            .locate(&cand.trip_id, fields.seg_no(), fields.offset())
            .unwrap_or(relay_point);

        if haversine_meters(relay_point, claim_point) > self.max_ble_range_meters {
            return Err(RejectReason::Implausible);
        }

        let beacon_time = beacon_unix_secs(cand.epoch, fields.minute());
        if let Some(prev) = self.presence_current.get(&cand.trip_id) {
            let dt = beacon_time.abs_diff(prev.last_beacon_unix_secs);
            let dist = haversine_meters(prev.anchor_point, claim_point);
            if dt == 0 {
                if dist > self.max_ble_range_meters {
                    return Err(RejectReason::Implausible);
                }
            } else {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "selisih detik perjalanan gunung tidak memerlukan presisi di atas 53-bit mantissa"
                )]
                let speed_mps = dist / (dt as f64);
                if speed_mps > self.max_movement_speed_mps {
                    return Err(RejectReason::Implausible);
                }
            }
        }

        Ok(AcceptedObservation {
            observation_id: obs_id,
            beacon_id: record.beacon_id(),
            raw_record: record.to_bytes(),
            trip_id: cand.trip_id,
            relay_device_id: *relay_device_id,
            epoch: cand.epoch,
            minute: fields.minute(),
            beacon_unix_secs: beacon_time,
            rx_time: record.rx_time,
            rx_lat_e7: record.rx_lat_e7,
            rx_lon_e7: record.rx_lon_e7,
            rssi: record.rssi,
            seg_no: fields.seg_no(),
            offset: fields.offset(),
            sos: fields.sos(),
            moving: fields.moving(),
            off_trail: fields.off_trail(),
            alert_ack: fields.alert_ack(),
            battery_level: fields.battery_level(),
            status_bits: u8::from(fields.sos()) << 6
                | u8::from(fields.moving()) << 5
                | u8::from(fields.off_trail()) << 4
                | u8::from(fields.alert_ack()) << 3
                | fields.battery_level(),
        })
    }

    fn commit_accepted(&mut self, obs: AcceptedObservation) {
        self.seen_observation_ids
            .insert(obs.observation_id, SeenOutcome::Accepted);
        self.seen_trip_slots
            .insert((obs.trip_id, obs.epoch, obs.minute));

        let should_update_presence = self
            .presence_current
            .get(&obs.trip_id)
            .is_none_or(|prev| obs.beacon_unix_secs >= prev.last_beacon_unix_secs);

        if should_update_presence {
            self.presence_current.insert(
                obs.trip_id,
                PresenceState {
                    trip_id: obs.trip_id,
                    last_beacon_unix_secs: obs.beacon_unix_secs,
                    last_rx_time: obs.rx_time,
                    last_relay_device_id: obs.relay_device_id,
                    seg_no: obs.seg_no,
                    offset: obs.offset,
                    sos: obs.sos,
                    moving: obs.moving,
                    off_trail: obs.off_trail,
                    alert_ack: obs.alert_ack,
                    battery_level: obs.battery_level,
                    anchor_point: GeoPointE7 {
                        lat_e7: obs.rx_lat_e7,
                        lon_e7: obs.rx_lon_e7,
                    },
                },
            );
        }

        self.observations.push(obs);
    }

    fn record_rejection(
        &mut self,
        record_index: usize,
        observation_id: Option<[u8; ID_LEN]>,
        reason: RejectReason,
        rejected: &mut Vec<RejectedObservation>,
    ) {
        let counter = self.reject_counters.entry(reason).or_insert(0);
        *counter = counter.saturating_add(1);
        rejected.push(RejectedObservation {
            record_index,
            observation_id,
            reason,
        });
    }
}

/// Menghitung jarak permukaan bumi (meter) menggunakan rumus Haversine.
#[must_use]
pub fn haversine_meters(a: GeoPointE7, b: GeoPointE7) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = (f64::from(a.lat_e7) * 1e-7).to_radians();
    let lon1 = (f64::from(a.lon_e7) * 1e-7).to_radians();
    let lat2 = (f64::from(b.lat_e7) * 1e-7).to_radians();
    let lon2 = (f64::from(b.lon_e7) * 1e-7).to_radians();

    let dlat = lat2 - lat1;
    let dlon = lon2 - lon1;
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let h = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    let c = 2.0 * h.clamp(0.0, 1.0).sqrt().asin();
    EARTH_RADIUS_M * c
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use gfc_protocol::{derive_device_key, derive_trip_keys, encode, epoch_of, minute_of};
    use gfc_trust::cert::P256TestSigner;

    use super::*;

    struct StaticTrailLocator {
        point: GeoPointE7,
    }

    impl TrailLocator for StaticTrailLocator {
        fn locate(&self, _trip_id: &[u8; 16], _seg_no: u16, _offset: u8) -> Option<GeoPointE7> {
            Some(self.point)
        }
    }

    struct TestEnv {
        root: Ed25519Signer,
        region_cert: RegionKeyCert,
        relay_cert: DeviceCert,
        relay_p256: P256TestSigner,
        revocations: RevocationList,
        trip_id: [u8; 16],
        trip_keys: BeaconKeys,
        trip_index: TripIndex,
    }

    fn setup_env() -> TestEnv {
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

        let relay_p256 = P256TestSigner::generate().unwrap();
        let relay_id = [0xD1; 16];
        let relay_cert = DeviceCert::issue(
            &region,
            relay_id,
            "tn-semeru",
            relay_p256.public_key_bytes(),
            1_000,
            9_000_000_000,
        )
        .unwrap();

        let revocations =
            RevocationList::issue(&root, 1, 1_500, BTreeSet::new(), BTreeSet::new()).unwrap();

        let hiker_dev_id = [0xBB; 16];
        let trip_id = [0xCC; 16];
        let k_dev = derive_device_key(&[0x77; 32], &hiker_dev_id);
        let trip_keys = derive_trip_keys(&k_dev, &trip_id);

        let base_t = 1_796_860_800u64;
        let base_epoch = epoch_of(base_t);
        let mut trip_index = TripIndex::new();
        trip_index.register_trip_epochs(trip_id, &trip_keys, base_epoch - 1, base_epoch + 2);

        TestEnv {
            root,
            region_cert,
            relay_cert,
            relay_p256,
            revocations,
            trip_id,
            trip_keys,
            trip_index,
        }
    }

    fn sign_bundle(env: &TestEnv, batch_seq: u64, raw_records: &[u8]) -> Vec<u8> {
        let digest = compute_bundle_digest(&env.relay_cert.device_id, batch_seq, raw_records);
        env.relay_p256.sign(&digest).unwrap()
    }

    #[test]
    fn ingest_accepts_valid_bundle_is_idempotent_and_issues_verifiable_receipt() {
        let env = setup_env();
        let mut ledger = PresenceLedger::new();

        let t0 = 1_796_860_810u64;
        let epoch = epoch_of(t0);
        let minute = minute_of(t0);
        let fields = BeaconFields::new(12, 30, 6, minute)
            .unwrap()
            .with_moving(true);
        let beacon = encode(&env.trip_keys, epoch, &fields);

        let rec = ObservationRecord {
            beacon,
            rx_time: u32::try_from(t0 + 2).unwrap(),
            rx_lat_e7: -81_077_000, // Semeru ~ -8.1077
            rx_lon_e7: 1_129_220_000,
            rssi: -72,
            flags: 0,
        };
        let raw = rec.to_bytes();
        let sig = sign_bundle(&env, 1, &raw);
        let upload = BundleUpload {
            relay_cert: &env.relay_cert,
            batch_seq: 1,
            raw_records: &raw,
            relay_signature: &sig,
        };

        let res = ledger
            .ingest_bundle(
                &upload,
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &NoopTrailLocator,
                &env.root,
                t0 + 10,
            )
            .unwrap();

        assert_eq!(res.newly_inserted, 1);
        assert_eq!(res.idempotent_replays, 0);
        assert!(res.rejected.is_empty());
        assert_eq!(ledger.observations().len(), 1);
        assert_eq!(ledger.presence_for_trip(&env.trip_id).unwrap().seg_no, 12);

        let digest = compute_bundle_digest(&env.relay_cert.device_id, 1, &raw);
        assert!(
            res.receipt
                .verify_for_ids(&env.root.public_key(), &digest, &res.accepted_ids)
                .is_ok()
        );

        // Unggah ulang bundel yang persis sama -> idempoten, tidak menambah entri baru
        let res_retry = ledger
            .ingest_bundle(
                &upload,
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &NoopTrailLocator,
                &env.root,
                t0 + 15,
            )
            .unwrap();
        assert_eq!(res_retry.newly_inserted, 0);
        assert_eq!(res_retry.idempotent_replays, 1);
        assert_eq!(ledger.observations().len(), 1);
    }

    #[test]
    fn ingest_classifies_bad_mac_replay_implausible_revoked_and_out_of_window() {
        let env = setup_env();
        let mut ledger = PresenceLedger::new();
        let t0 = 1_796_860_810u64;
        let epoch = epoch_of(t0);
        let minute = minute_of(t0);

        let valid_fields = BeaconFields::new(5, 10, 5, minute).unwrap();
        let valid_beacon = encode(&env.trip_keys, epoch, &valid_fields);

        let mut bad_mac_beacon = valid_beacon;
        bad_mac_beacon[12] ^= 0xFF;

        let out_of_window_beacon = encode(&env.trip_keys, epoch + 10, &valid_fields);

        let trail_anchor = GeoPointE7 {
            lat_e7: -81_077_000,
            lon_e7: 1_129_220_000,
        };
        let locator = StaticTrailLocator {
            point: trail_anchor,
        };

        let mut bundle_bytes = Vec::new();
        // 0: Valid
        bundle_bytes.extend_from_slice(
            &ObservationRecord {
                beacon: valid_beacon,
                rx_time: u32::try_from(t0 + 1).unwrap(),
                rx_lat_e7: trail_anchor.lat_e7,
                rx_lon_e7: trail_anchor.lon_e7,
                rssi: -68,
                flags: 0,
            }
            .to_bytes(),
        );
        // 1: Replay (slot minute sama, rx_time beda 1 detik)
        bundle_bytes.extend_from_slice(
            &ObservationRecord {
                beacon: valid_beacon,
                rx_time: u32::try_from(t0 + 2).unwrap(),
                rx_lat_e7: trail_anchor.lat_e7,
                rx_lon_e7: trail_anchor.lon_e7,
                rssi: -70,
                flags: 0,
            }
            .to_bytes(),
        );
        // 2: BadMac
        bundle_bytes.extend_from_slice(
            &ObservationRecord {
                beacon: bad_mac_beacon,
                rx_time: u32::try_from(t0 + 3).unwrap(),
                rx_lat_e7: trail_anchor.lat_e7,
                rx_lon_e7: trail_anchor.lon_e7,
                rssi: -75,
                flags: 0,
            }
            .to_bytes(),
        );
        // 3: Implausible (relay berada 20 km dari titik jalur)
        let next_minute_beacon = encode(
            &env.trip_keys,
            epoch,
            &BeaconFields::new(5, 11, 5, minute + 1).unwrap(),
        );
        bundle_bytes.extend_from_slice(
            &ObservationRecord {
                beacon: next_minute_beacon,
                rx_time: u32::try_from(t0 + 65).unwrap(),
                rx_lat_e7: trail_anchor.lat_e7 + 2_000_000, // ~22 km
                rx_lon_e7: trail_anchor.lon_e7,
                rssi: -80,
                flags: 0,
            }
            .to_bytes(),
        );
        // 4: OutOfWindow
        bundle_bytes.extend_from_slice(
            &ObservationRecord {
                beacon: out_of_window_beacon,
                rx_time: u32::try_from(t0 + 4).unwrap(),
                rx_lat_e7: trail_anchor.lat_e7,
                rx_lon_e7: trail_anchor.lon_e7,
                rssi: -85,
                flags: 0,
            }
            .to_bytes(),
        );

        let sig = sign_bundle(&env, 2, &bundle_bytes);
        let upload = BundleUpload {
            relay_cert: &env.relay_cert,
            batch_seq: 2,
            raw_records: &bundle_bytes,
            relay_signature: &sig,
        };

        let res = ledger
            .ingest_bundle(
                &upload,
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &locator,
                &env.root,
                t0 + 100,
            )
            .unwrap();

        assert_eq!(res.newly_inserted, 1);
        assert_eq!(res.rejected.len(), 4);
        assert_eq!(res.rejected[0].reason, RejectReason::Replay);
        assert_eq!(res.rejected[1].reason, RejectReason::BadMac);
        assert_eq!(res.rejected[2].reason, RejectReason::Implausible);
        assert_eq!(res.rejected[3].reason, RejectReason::OutOfWindow);

        // Uji penolakan Revoked pada trip yang dicabut
        let revoked_list = RevocationList::issue(
            &env.root,
            2,
            t0 + 120,
            BTreeSet::new(),
            BTreeSet::from([env.trip_id]),
        )
        .unwrap();
        let minute2_beacon = encode(
            &env.trip_keys,
            epoch,
            &BeaconFields::new(5, 12, 5, minute + 2).unwrap(),
        );
        let rec_revoked = ObservationRecord {
            beacon: minute2_beacon,
            rx_time: u32::try_from(t0 + 130).unwrap(),
            rx_lat_e7: trail_anchor.lat_e7,
            rx_lon_e7: trail_anchor.lon_e7,
            rssi: -70,
            flags: 0,
        }
        .to_bytes();
        let sig_rev = sign_bundle(&env, 3, &rec_revoked);
        let res_rev = ledger
            .ingest_bundle(
                &BundleUpload {
                    relay_cert: &env.relay_cert,
                    batch_seq: 3,
                    raw_records: &rec_revoked,
                    relay_signature: &sig_rev,
                },
                &env.root.public_key(),
                &env.region_cert,
                &revoked_list,
                &env.trip_index,
                &locator,
                &env.root,
                t0 + 140,
            )
            .unwrap();
        assert_eq!(res_rev.rejected.len(), 1);
        assert_eq!(res_rev.rejected[0].reason, RejectReason::Revoked);
    }

    #[test]
    fn ingest_filters_duplicate_raw_packets_in_layer1_within_ttl() {
        let env = setup_env();
        let mut ledger = PresenceLedger::new();

        let t0 = 1_796_860_810u64;
        let epoch = epoch_of(t0);
        let minute = minute_of(t0);
        let fields = BeaconFields::new(8, 20, 7, minute).unwrap();
        let beacon = encode(&env.trip_keys, epoch, &fields);

        let rec = ObservationRecord {
            beacon,
            rx_time: u32::try_from(t0 + 2).unwrap(),
            rx_lat_e7: -81_077_000,
            rx_lon_e7: 1_129_220_000,
            rssi: -65,
            flags: 0,
        };
        let raw = rec.to_bytes();

        // Mule pertama mengunggah rekaman mentah 27 byte -> diterima Lapis 2.
        let sig_1 = sign_bundle(&env, 10, &raw);
        let res_1 = ledger
            .ingest_bundle(
                &BundleUpload {
                    relay_cert: &env.relay_cert,
                    batch_seq: 10,
                    raw_records: &raw,
                    relay_signature: &sig_1,
                },
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &NoopTrailLocator,
                &env.root,
                t0 + 5,
            )
            .unwrap();
        assert_eq!(res_1.newly_inserted, 1);
        assert!(res_1.rejected.is_empty());

        // Mule kedua (relay berbeda) mengunggah raw_records identik dalam TTL 120 detik.
        let relay2_p256 = P256TestSigner::generate().unwrap();
        let region_signer = Ed25519Signer::from_seed([0x22; 32]).unwrap();
        let relay2_cert = DeviceCert::issue(
            &region_signer,
            [0xD2; 16],
            "tn-semeru",
            relay2_p256.public_key_bytes(),
            1_000,
            9_000_000_000,
        )
        .unwrap();
        let digest_2 = compute_bundle_digest(&relay2_cert.device_id, 1, &raw);
        let sig_2 = relay2_p256.sign(&digest_2).unwrap();

        let res_2 = ledger
            .ingest_bundle(
                &BundleUpload {
                    relay_cert: &relay2_cert,
                    batch_seq: 1,
                    raw_records: &raw,
                    relay_signature: &sig_2,
                },
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &NoopTrailLocator,
                &env.root,
                t0 + 30,
            )
            .unwrap();

        // Disaring diam-diam di Lapis 1 sebelum evaluasi Lapis 2.
        assert_eq!(res_2.newly_inserted, 0);
        assert_eq!(res_2.idempotent_replays, 0);
        assert!(res_2.accepted_ids.is_empty());
        assert!(res_2.rejected.is_empty());
        assert_eq!(ledger.reject_count(RejectReason::Replay), 0);
        assert_eq!(ledger.observations().len(), 1);

        // Setelah TTL 120 detik berlalu, paket lolos Lapis 1 lalu ditolak Lapis 2 sebagai Replay.
        let digest_3 = compute_bundle_digest(&relay2_cert.device_id, 2, &raw);
        let sig_3 = relay2_p256.sign(&digest_3).unwrap();
        let res_3 = ledger
            .ingest_bundle(
                &BundleUpload {
                    relay_cert: &relay2_cert,
                    batch_seq: 2,
                    raw_records: &raw,
                    relay_signature: &sig_3,
                },
                &env.root.public_key(),
                &env.region_cert,
                &env.revocations,
                &env.trip_index,
                &NoopTrailLocator,
                &env.root,
                t0 + 130,
            )
            .unwrap();

        assert_eq!(res_3.newly_inserted, 0);
        assert_eq!(res_3.rejected.len(), 1);
        assert_eq!(res_3.rejected[0].reason, RejectReason::Replay);
        assert_eq!(ledger.reject_count(RejectReason::Replay), 1);
    }
}
