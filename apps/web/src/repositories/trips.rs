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

/// Inserts or updates a trip. The dev-only `device_key` is persisted so the
/// server can rebuild `K_trip` without trusting the client on later requests.
pub async fn upsert_trip(
    trip_id: &[u8; 16],
    volcano_code: &str,
    epoch_start: u64,
    epoch_end: u64,
    mode: OperationalMode,
    device_key: &[u8; 16],
    mountain_id: Option<&str>,
) -> laravel::Result<()> {
    let trip_bytes = trip_id.as_slice();
    let device_key_bytes = device_key.as_slice();
    let mode = mode_str(mode);
    db::query!(
        r#"
        INSERT INTO trips
            (trip_id, volcano_code, epoch_start, epoch_end, mode, device_key, mountain_id, status)
        VALUES
            ({trip_bytes}, {volcano_code}, {epoch_start}, {epoch_end},
             {mode}, {device_key_bytes}, {mountain_id}, 'active')
        ON CONFLICT (trip_id) DO UPDATE SET
            volcano_code = EXCLUDED.volcano_code,
            epoch_start = EXCLUDED.epoch_start,
            epoch_end = EXCLUDED.epoch_end,
            mode = EXCLUDED.mode,
            device_key = EXCLUDED.device_key,
            mountain_id = COALESCE(EXCLUDED.mountain_id, trips.mountain_id),
            revoked = FALSE,
            updated_at = NOW()
        "#
    )
    .insert()
    .await?;
    Ok(())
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

/// Loads every non-revoked trip. Callers clamp the epoch range before filling a
/// `TripIndex` so a long-running trip does not explode the precompute table.
pub async fn load_trips() -> laravel::Result<Vec<TripRow>> {
    db::query!(
        r#"
        SELECT trip_id, volcano_code, epoch_start, epoch_end, mode, device_key, mountain_id
        FROM trips
        WHERE revoked = FALSE
        "#
    )
    .select_as::<TripRow>()
    .await
}
