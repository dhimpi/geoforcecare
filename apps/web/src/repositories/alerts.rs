//! Signed-alert persistence and the DB-backed active-alert feed.

use gfc_trust::alert::{AlertMode, SignedAlert};
use laravel::db::{self, FromRow};

/// A stored alert with its full signed payload for byte-for-byte re-serving.
#[derive(Debug, Clone, FromRow)]
pub struct AlertRow {
    pub alert_id: String,
    #[db(json)]
    pub signed_alert_json: SignedAlert,
}

/// Persists a signed alert. Re-issuing the same `alert_id` keeps the original
/// signature so every client sees the same bytes.
pub async fn insert_alert(signed: &SignedAlert) -> laravel::Result<()> {
    let value =
        serde_json::to_value(signed).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let signed_json = db::Json(value);
    let alert_id = signed.alert_id.as_str();
    let mode = signed.mode.as_str();
    let source = signed.source.as_str();
    let volcano_code = signed.volcano_code.as_str();
    let level_text = signed.level_text.as_str();
    let recommendation_text = signed.recommendation_text.as_str();
    let zone_ref = signed.zone_ref.as_str();
    let signature = signed.signature.as_slice();
    db::query!(
        r#"
        INSERT INTO signed_alerts
            (alert_id, mode, source, volcano_code, level_text, recommendation_text,
             magma_published_at, gfc_fetched_at, gfc_signed_at, ttl_secs, zone_ref,
             signature, signed_alert_json)
        VALUES
            ({alert_id}, {mode}, {source}, {volcano_code}, {level_text},
             {recommendation_text}, {signed.magma_published_at},
             {signed.gfc_fetched_at}, {signed.gfc_signed_at}, {signed.ttl_secs},
             {zone_ref}, {signature}, {signed_json})
        ON CONFLICT (alert_id) DO NOTHING
        "#
    )
    .insert()
    .await?;
    Ok(())
}

/// Returns unexpired alerts for `mode`, optionally filtered by volcano code.
pub async fn list_active(
    mode: AlertMode,
    volcano_code: Option<&str>,
    now_unix: u64,
) -> laravel::Result<Vec<SignedAlert>> {
    let mode = mode.as_str();
    let rows = db::query!(
        r#"
        SELECT alert_id, signed_alert_json
        FROM signed_alerts
        WHERE mode = {mode}
          AND (gfc_signed_at + ttl_secs) >= {now_unix}
          AND ({volcano_code}::text IS NULL OR UPPER(volcano_code) = UPPER({volcano_code}::text))
        ORDER BY gfc_signed_at DESC
        "#
    )
    .select_as::<AlertRow>()
    .await?;
    Ok(rows.into_iter().map(|row| row.signed_alert_json).collect())
}
