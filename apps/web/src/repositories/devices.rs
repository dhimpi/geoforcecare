//! Activated relay/hiker devices and their region-issued certificates.

use gfc_trust::cert::DeviceCert;
use laravel::db::{self, FromRow};

/// A device row joined with its active/revoked status.
#[derive(Debug, Clone, FromRow)]
pub struct DeviceRow {
    pub id: Vec<u8>,
    pub kind: String,
    pub region_id: String,
    #[db(json)]
    pub cert_json: DeviceCert,
    pub trip_id: Option<Vec<u8>>,
    pub revoked: bool,
}

/// Stores the certificate issued by the server's region key. The client only
/// proves possession of the matching P-256 key when it signs a bundle.
///
/// `trip_id` is `Some` for a `hiker` device (bound to one trip) and `None` for a
/// `krb_resident` device, which is not tied to any trip.
pub async fn upsert_device(
    device_id: &[u8; 16],
    kind: &str,
    public_key: &[u8],
    cert: &DeviceCert,
    trip_id: Option<&[u8; 16]>,
) -> laravel::Result<()> {
    let cert_json = serde_json::to_value(cert).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let cert_json = db::Json(cert_json);
    let device_bytes = device_id.as_slice();
    let trip_bytes: Option<&[u8]> = trip_id.map(|trip| trip.as_slice());
    let region_id = cert.region_id.as_str();
    db::query!(
        r#"
        INSERT INTO devices (id, kind, public_key, cert_json, region_id, trip_id)
        VALUES ({device_bytes}, {kind}, {public_key}, {cert_json}, {region_id}, {trip_bytes})
        ON CONFLICT (id) DO UPDATE SET
            kind = EXCLUDED.kind,
            public_key = EXCLUDED.public_key,
            cert_json = EXCLUDED.cert_json,
            region_id = EXCLUDED.region_id,
            trip_id = EXCLUDED.trip_id
        "#
    )
    .insert()
    .await?;
    Ok(())
}

/// Loads a device's certificate by id. Returns `None` when the device has never
/// activated.
pub async fn load_device(device_id: &[u8; 16]) -> laravel::Result<Option<DeviceRow>> {
    let device_bytes = device_id.as_slice();
    db::query!(
        r#"
        SELECT id, kind, region_id, cert_json, trip_id, (revoked_at IS NOT NULL) AS revoked
        FROM devices
        WHERE id = {device_bytes}
        "#
    )
    .select_one_as::<DeviceRow>()
    .await
}

/// Marks a device as revoked so later ingests reject it.
pub async fn revoke_device(device_id: &[u8; 16]) -> laravel::Result<()> {
    let device_bytes = device_id.as_slice();
    db::query!("UPDATE devices SET revoked_at = NOW() WHERE id = {device_bytes} AND revoked_at IS NULL")
        .update()
        .await?;
    Ok(())
}
