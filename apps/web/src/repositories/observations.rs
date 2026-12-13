//! Persistence for accepted observations, `presence_current`, rejection audit
//! rows, and custody receipts. Call inside `db::transaction` so a bundle lands
//! atomically.

use gfc_exposure::headcount::PresenceSnapshot;
use gfc_exposure::{LatLon, OperationalMode};
use gfc_ledger::ingest::{AcceptedObservation, RejectedObservation};
use gfc_ledger::receipt::CustodyReceipt;
use laravel::db::{self, FromRow};

use super::mode_str;

/// Compact observation sample used to reconstruct a trip's battery trajectory.
#[derive(Debug, Clone, FromRow)]
pub struct TripBatteryRow {
    pub rx_time: i64,
    pub rssi: i16,
    pub status_bits: i16,
}

/// Loads one battery sample per beacon for `(trip_id, mode)`, oldest first.
///
/// A beacon heard by several relays is stored once per relay (each relay is extra
/// evidence of position, CLAUDE.md §6.3), but it is a single moment of the hiker's
/// battery. So the history keeps one row per `beacon_id`, the earliest reception,
/// and `limit` applies after that, so duplicates cannot crowd out older samples.
/// Rows without decoded `status_bits` are skipped: the relay's own `flags` are not
/// the beacon's status and must not be read as a battery level.
pub async fn load_trip_battery_history(
    trip_id: &[u8; 16],
    mode: OperationalMode,
    limit: i64,
) -> laravel::Result<Vec<TripBatteryRow>> {
    let trip_bytes = trip_id.as_slice();
    let mode = mode_str(mode);
    let clamped_limit = limit.clamp(1, 512);
    let mut rows = db::query!(
        r#"
        SELECT rx_time, rssi, status_bits
        FROM (
            SELECT DISTINCT ON (beacon_id) rx_time, rssi, status_bits
            FROM presence_observations
            WHERE trip_id = {trip_bytes}
              AND mode = {mode}
              AND verified = TRUE
              AND status_bits IS NOT NULL
            ORDER BY beacon_id, rx_time ASC
        ) AS per_beacon
        ORDER BY rx_time DESC
        LIMIT {clamped_limit}
        "#
    )
    .select_as::<TripBatteryRow>()
    .await?;
    rows.reverse();
    Ok(rows)
}

/// Writes one ingested bundle. Returns the number of observation rows actually
/// inserted (re-uploads insert nothing thanks to `ON CONFLICT (packet_id)`).
pub async fn persist_bundle(
    mode: OperationalMode,
    accepted: &[AcceptedObservation],
    rejected: &[RejectedObservation],
    receipt: &CustodyReceipt,
    batch_seq: u64,
) -> laravel::Result<u64> {
    let mode = mode_str(mode);
    let mut inserted = 0u64;

    for obs in accepted {
        let lon = f64::from(obs.rx_lon_e7) * 1e-7;
        let lat = f64::from(obs.rx_lat_e7) * 1e-7;
        let obs_id = obs.observation_id.as_slice();
        let beacon_id = obs.beacon_id.as_slice();
        let trip_id = obs.trip_id.as_slice();
        let relay_id = obs.relay_device_id.as_slice();
        let raw_record = obs.raw_record.as_slice();
        let rssi = i16::from(obs.rssi);
        let status_bits = i16::from(obs.status_bits);
        let seg_no = i32::from(obs.seg_no);
        let seg_offset = i16::from(obs.offset);
        let battery = i16::from(obs.battery_level);

        inserted += db::query!(
            r#"
            INSERT INTO presence_observations
                (packet_id, beacon_id, trip_id, relay_device_id, rx_time, location,
                 rssi, flags, raw_record, mode, seg_no, seg_offset, status_bits, verified)
            VALUES
                ({obs_id}, {beacon_id}, {trip_id}, {relay_id}, {obs.rx_time},
                 ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326)::geography,
                 {rssi}, {status_bits}, {raw_record}, {mode},
                 {seg_no}, {seg_offset}, {status_bits}, TRUE)
            ON CONFLICT (packet_id) DO NOTHING
            "#
        )
        .insert()
        .await?
        .rows_affected();

        db::query!(
            r#"
            INSERT INTO presence_current
                (trip_id, mode, last_seen, last_geom, seg_no, seg_offset, battery_level, flags)
            VALUES
                ({trip_id}, {mode}, {obs.beacon_unix_secs},
                 ST_SetSRID(ST_MakePoint({lon}, {lat}), 4326),
                 {seg_no}, {seg_offset}, {battery}, {status_bits})
            ON CONFLICT (trip_id) DO UPDATE SET
                mode = EXCLUDED.mode,
                last_seen = EXCLUDED.last_seen,
                last_geom = EXCLUDED.last_geom,
                seg_no = EXCLUDED.seg_no,
                seg_offset = EXCLUDED.seg_offset,
                battery_level = EXCLUDED.battery_level,
                flags = EXCLUDED.flags,
                updated_at = NOW()
            WHERE EXCLUDED.last_seen >= presence_current.last_seen
            "#
        )
        .insert()
        .await?;
    }

    let digest = receipt.batch_digest.as_slice();
    for rejected in rejected {
        let observation_id = rejected.observation_id.map(|id| id.to_vec());
        let record_index = i32::try_from(rejected.record_index).unwrap_or(i32::MAX);
        let reason = rejected.reason.code();
        db::query!(
            r#"
            INSERT INTO rejected_observations
                (bundle_digest, record_index, observation_id, reason, mode)
            VALUES
                ({digest}, {record_index}, {observation_id}, {reason}, {mode})
            ON CONFLICT (bundle_digest, record_index) DO NOTHING
            "#
        )
        .insert()
        .await?;
    }

    let receipt_json = serde_json::to_value(receipt).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let receipt_json = db::Json(receipt_json);
    let relay_id = receipt.relay_device_id.as_slice();
    let merkle_root = receipt.merkle_root.as_slice();
    let signature = receipt.signature.as_slice();
    let accepted_count = i32::try_from(receipt.accepted_count).unwrap_or(i32::MAX);
    db::query!(
        r#"
        INSERT INTO custody_receipts
            (bundle_digest, relay_device_id, device_id, batch_seq, merkle_root,
             accepted_count, issued_at, signature, receipt_json)
        VALUES
            ({digest}, {relay_id}, {relay_id}, {batch_seq}, {merkle_root},
             {accepted_count}, {receipt.server_time}, {signature}, {receipt_json})
        ON CONFLICT (bundle_digest) DO NOTHING
        "#
    )
    .insert()
    .await?;

    Ok(inserted)
}

/// One `presence_current` row as the Posko SAR list needs it.
#[derive(Debug, Clone, FromRow)]
pub struct ResponderRow {
    pub trip_id: Vec<u8>,
    pub last_seen: i64,
    pub battery_level: Option<i16>,
    pub flags: Option<i16>,
}

/// Latest presence of every trip in one mode, oldest sighting first, for the
/// Posko non-responder list. A mode never reads the other mode's rows
/// (CLAUDE.md §10.2). `current_snapshots` (headcount) is left unchanged.
pub async fn current_responders(mode: OperationalMode) -> laravel::Result<Vec<ResponderRow>> {
    let mode_label = mode_str(mode);
    db::query!(
        r#"
        SELECT trip_id, last_seen, battery_level, flags
        FROM presence_current
        WHERE mode = {mode_label}
        ORDER BY last_seen ASC
        "#
    )
    .select_as::<ResponderRow>()
    .await
}

#[derive(Debug, FromRow)]
struct PresenceRow {
    trip_id: Vec<u8>,
    lat: f64,
    lon: f64,
    flags: Option<i16>,
}

/// Current positions for one mode from `presence_current`, for headcount. A mode
/// never reads the other mode's rows (CLAUDE.md §10.2).
pub async fn current_snapshots(mode: OperationalMode) -> laravel::Result<Vec<PresenceSnapshot>> {
    let mode_label = mode_str(mode);
    let rows = db::query!(
        r#"
        SELECT trip_id, ST_Y(last_geom) AS lat, ST_X(last_geom) AS lon, flags
        FROM presence_current
        WHERE mode = {mode_label} AND last_geom IS NOT NULL
        "#
    )
    .select_as::<PresenceRow>()
    .await?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let trip_id = <[u8; 16]>::try_from(row.trip_id.as_slice()).ok()?;
            let position = LatLon::new(row.lat, row.lon).ok()?;
            // Status bits as written by ingest: sos << 6, moving << 5, off_trail << 4.
            let flags = row.flags.unwrap_or(0);
            Some(PresenceSnapshot {
                trip_id,
                mode,
                position,
                sos: flags & (1 << 6) != 0,
                moving: flags & (1 << 5) != 0,
                off_trail: flags & (1 << 4) != 0,
            })
        })
        .collect())
}
