//! Append-only transparency log and monotonic revocation list persistence.

use gfc_trust::revocation::RevocationList;
use gfc_trust::transparency::{GENESIS_PREV_HASH, TransparencyEntry, TransparencyEvent};
use laravel::db::{self, FromRow};

#[derive(Debug, FromRow)]
struct EntryRow {
    #[db(json)]
    entry: TransparencyEntry,
}

/// Appends an event to the hash chain, reading the previous head from the DB so
/// the chain survives restarts.
///
/// Must run inside the caller's transaction: the table lock taken here holds
/// until commit, so concurrent appends read the head one after another instead
/// of forking the chain (`UNIQUE (prev_hash)` backs this up). Outside a
/// transaction PostgreSQL refuses `LOCK TABLE`, which fails closed.
pub async fn append(event: &TransparencyEvent, timestamp: u64) -> laravel::Result<TransparencyEntry> {
    db::query!("LOCK TABLE transparency_log IN EXCLUSIVE MODE")
        .statement()
        .await?;
    let count: i64 = db::query!("SELECT COUNT(*) FROM transparency_log")
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
    let index = u64::try_from(count).unwrap_or(0);

    let previous: Vec<u8> = db::query!("SELECT entry_hash FROM transparency_log ORDER BY seq DESC LIMIT 1")
        .scalar::<Vec<u8>>()
        .await?
        .unwrap_or_else(|| GENESIS_PREV_HASH.to_vec());
    let mut prev_hash = GENESIS_PREV_HASH;
    if previous.len() == prev_hash.len() {
        prev_hash.copy_from_slice(&previous);
    }

    let entry_hash = TransparencyEntry::compute_hash(index, timestamp, &prev_hash, event);
    let entry = TransparencyEntry {
        index,
        timestamp,
        prev_hash,
        event: event.clone(),
        entry_hash,
    };

    let value = serde_json::to_value(&entry).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let entry_json = db::Json(value);
    let prev_bytes = entry.prev_hash.as_slice();
    let hash_bytes = entry.entry_hash.as_slice();
    db::query!(
        r#"
        INSERT INTO transparency_log (prev_hash, entry, entry_hash)
        VALUES ({prev_bytes}, {entry_json}, {hash_bytes})
        "#
    )
    .insert()
    .await?;

    Ok(entry)
}

/// Loads the whole chain in append order.
pub async fn load_entries() -> laravel::Result<Vec<TransparencyEntry>> {
    let rows = db::query!("SELECT entry FROM transparency_log ORDER BY seq ASC")
        .select_as::<EntryRow>()
        .await?;
    Ok(rows.into_iter().map(|row| row.entry).collect())
}

#[derive(Debug, FromRow)]
pub struct RevocationRow {
    pub version: i64,
    pub published_at: i64,
    #[db(json)]
    pub revocation_json: RevocationList,
}

/// Latest published revocation list, if any.
pub async fn latest_revocation() -> laravel::Result<Option<RevocationList>> {
    let row = db::query!(
        r#"
        SELECT version, published_at, revocation_json
        FROM revocation_lists
        ORDER BY version DESC
        LIMIT 1
        "#
    )
    .select_one_as::<RevocationRow>()
    .await?;
    Ok(row.map(|row| row.revocation_json))
}

/// Serialises revocation publishers for the rest of the caller's transaction, so
/// the list a publisher extends is still the latest when it commits.
pub async fn lock_revocations() -> laravel::Result<()> {
    db::query!("LOCK TABLE revocation_lists IN EXCLUSIVE MODE")
        .statement()
        .await?;
    Ok(())
}

/// Persists a signed revocation list. The DB trigger rejects non-monotonic
/// versions, so callers must pass the next sequence number.
pub async fn insert_revocation(list: &RevocationList) -> laravel::Result<()> {
    let value = serde_json::to_value(list).map_err(|error| laravel::Error::msg(error.to_string()))?;
    let revocation_json = db::Json(value);
    let signature = list.signature.as_slice();
    db::query!(
        r#"
        INSERT INTO revocation_lists (version, published_at, revocation_json, signature)
        VALUES ({list.seq_no}, {list.published_at}, {revocation_json}, {signature})
        "#
    )
    .insert()
    .await?;
    Ok(())
}
