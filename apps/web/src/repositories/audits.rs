//! Audit-log rows and rejection counters surfaced by `audit/log`.

use gfc_exposure::OperationalMode;
use laravel::db::{self, FromRow};

use super::mode_str;

#[derive(Debug, FromRow)]
struct ReasonCount {
    reason: String,
    count: i64,
}

/// Per-reason rejection counters for one mode (CLAUDE.md §6.3).
pub async fn rejection_counts(mode: OperationalMode) -> laravel::Result<Vec<(String, u64)>> {
    let mode = mode_str(mode);
    let rows = db::query!(
        r#"
        SELECT reason, COUNT(*) AS count
        FROM rejected_observations
        WHERE mode = {mode}
        GROUP BY reason
        ORDER BY reason
        "#
    )
    .select_as::<ReasonCount>()
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.reason, u64::try_from(row.count).unwrap_or(0)))
        .collect())
}

/// Records an administrative action. `mode` must be `LIVE`, `SIMULASI`, or
/// `SYSTEM` to satisfy the table's check constraint.
pub async fn insert_audit(
    actor: &str,
    action: &str,
    mode: &str,
    target_id: Option<&str>,
    details: serde_json::Value,
) -> laravel::Result<()> {
    let details = db::Json(details);
    db::query!(
        r#"
        INSERT INTO audit_log (actor, action, mode, target_id, details)
        VALUES ({actor}, {action}, {mode}, {target_id}, {details})
        "#
    )
    .insert()
    .await?;
    Ok(())
}
