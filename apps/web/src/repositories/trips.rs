//! Trip registration rows used to rebuild the ledger's `TripIndex` per request.

use gfc_exposure::OperationalMode;
use laravel::db::{self, FromRow};

use super::mode_str;

/// A registered trip, isolated by operational mode.
#[derive(Debug, Clone, FromRow)]
pub struct TripRow {
    pub trip_id: Vec<u8>,
    pub volcano_code: String,
    pub epoch_start: i64,
    pub epoch_end: i64,
    pub mode: String,
    pub device_key: Option<Vec<u8>>,
    pub mountain_id: Option<String>,
}

/// Inserts a new trip. Returns `false` when `trip_id` already exists: an existing
/// trip is never overwritten (its key, mode, epochs and revocation stay as they
/// are). `booking_token_sha256` is the hex SHA-256 of the booking token; the token
/// itself is never stored. The dev-only `device_key` is persisted so the server
/// can rebuild `K_trip` without trusting the client on later requests.
#[allow(clippy::too_many_arguments)]
pub async fn insert_trip(
    trip_id: &[u8; 16],
    volcano_code: &str,
    epoch_start: u64,
    epoch_end: u64,
    mode: OperationalMode,
    device_key: &[u8; 16],
    mountain_id: Option<&str>,
    booking_token_sha256: &str,
) -> laravel::Result<bool> {
    let trip_bytes = trip_id.as_slice();
    let device_key_bytes = device_key.as_slice();
    let mode = mode_str(mode);
    let inserted = db::query!(
        r#"
        INSERT INTO trips
            (trip_id, volcano_code, epoch_start, epoch_end, mode, device_key, mountain_id, status,
             booking_token)
        VALUES
            ({trip_bytes}, {volcano_code}, {epoch_start}, {epoch_end},
             {mode}, {device_key_bytes}, {mountain_id}, 'active', {booking_token_sha256})
        ON CONFLICT (trip_id) DO NOTHING
        "#
    )
    .insert()
    .await?
    .rows_affected();
    Ok(inserted == 1)
}

/// The stored booking-token hash (hex SHA-256) of a trip, if it has one.
pub async fn booking_token_hash(trip_id: &[u8; 16]) -> laravel::Result<Option<String>> {
    let trip_bytes = trip_id.as_slice();
    let row = db::query!("SELECT booking_token FROM trips WHERE trip_id = {trip_bytes}")
        .select_one_as::<BookingTokenRow>()
        .await?;
    Ok(row.and_then(|row| row.booking_token))
}

#[derive(Debug, Clone, FromRow)]
struct BookingTokenRow {
    booking_token: Option<String>,
}

/// Loads one non-revoked trip by id.
pub async fn load_trip(trip_id: &[u8; 16]) -> laravel::Result<Option<TripRow>> {
    let trip_bytes = trip_id.as_slice();
    db::query!(
        r#"
        SELECT trip_id, volcano_code, epoch_start, epoch_end, mode, device_key, mountain_id
        FROM trips
        WHERE trip_id = {trip_bytes} AND revoked = FALSE
        "#
    )
    .select_one_as::<TripRow>()
    .await
}

/// Marks a trip as revoked. Never reset: revocation lists are cumulative, so
/// nothing un-revokes a trip.
pub async fn mark_revoked(trip_id: &[u8; 16]) -> laravel::Result<()> {
    let trip_bytes = trip_id.as_slice();
    db::query!("UPDATE trips SET revoked = TRUE, updated_at = NOW() WHERE trip_id = {trip_bytes} AND revoked = FALSE")
        .update()
        .await?;
    Ok(())
}

/// Reports whether a trip exists and has been revoked, so a caller can tell a
/// missing trip (`None`) from a revoked one (`Some(true)`).
pub async fn trip_revoked(trip_id: &[u8; 16]) -> laravel::Result<Option<bool>> {
    let trip_bytes = trip_id.as_slice();
    db::query!(
        r#"
        SELECT revoked
        FROM trips
        WHERE trip_id = {trip_bytes}
        "#
    )
    .select_one_as::<TripRevoked>()
    .await
    .map(|row| row.map(|row| row.revoked))
}

#[derive(Debug, Clone, FromRow)]
struct TripRevoked {
    pub revoked: bool,
}

/// Loads every trip, revoked ones included: ingest must still recognise a
/// revoked trip's beacons so the signed revocation list (cumulative, so it names
/// every revoked trip) rejects them as `revoked` rather than as unknown. Callers
/// clamp the epoch range before filling a `TripIndex` so a long-running trip does
/// not explode the precompute table.
pub async fn load_trips() -> laravel::Result<Vec<TripRow>> {
    db::query!(
        r#"
        SELECT trip_id, volcano_code, epoch_start, epoch_end, mode, device_key, mountain_id
        FROM trips
        "#
    )
    .select_as::<TripRow>()
    .await
}
