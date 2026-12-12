//! Official MAGMA-derived zones, always filtered by operational mode.

use gfc_exposure::OperationalMode;
use laravel::db::{self, FromRow};
use serde::Serialize;

use super::mode_str;

/// A stored zone without its geometry, which clients render separately.
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ZoneRow {
    pub id: String,
    pub mode: String,
    pub source: String,
    pub volcano_code: String,
    pub level_text: Option<String>,
    pub recommendation_text: String,
    pub parse_confidence: String,
    pub magma_published_at: Option<i64>,
    pub fetched_at: Option<i64>,
}

/// Lists zones for `mode` only; LIVE never returns SIMULASI rows.
pub async fn list_zones(mode: OperationalMode) -> laravel::Result<Vec<ZoneRow>> {
    let mode = mode_str(mode);
    db::query!(
        r#"
        SELECT id::text AS id, mode, source, volcano_code, level_text, recommendation_text,
               parse_confidence, magma_published_at, fetched_at
        FROM zones
        WHERE mode = {mode}
        ORDER BY volcano_code, id
        "#
    )
    .select_as::<ZoneRow>()
    .await
}
