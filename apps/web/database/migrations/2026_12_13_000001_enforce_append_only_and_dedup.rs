use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // 1. Rejected records were inserted without a key, so a relay re-uploading a
    //    bundle counted its rejections again. Keep the first row of each
    //    (bundle_digest, record_index) before the unique index goes on (this runs
    //    before the append-only trigger below exists).
    db::query!(
        tx,
        r#"
        DELETE FROM rejected_observations newer
        USING rejected_observations older
        WHERE newer.bundle_digest = older.bundle_digest
          AND newer.record_index = older.record_index
          AND newer.id > older.id
        "#
    )
    .statement()
    .await?;
    db::query!(
        tx,
        r#"
        CREATE UNIQUE INDEX IF NOT EXISTS idx_rejected_observations_bundle_record
            ON rejected_observations (bundle_digest, record_index)
        "#
    )
    .statement()
    .await?;

    // 2. One successor per log entry: two concurrent appends that read the same
    //    head can no longer both commit and fork the hash chain.
    db::query!(
        tx,
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_transparency_log_prev_hash ON transparency_log (prev_hash)"
    )
    .statement()
    .await?;

    // 3. Append-only for real: refuse UPDATE and DELETE on ledger and audit tables.
    db::query!(
        tx,
        r#"
        CREATE OR REPLACE FUNCTION gfc_reject_append_only_change() RETURNS trigger AS $$
        BEGIN
            RAISE EXCEPTION 'table % is append-only: % is not allowed', TG_TABLE_NAME, TG_OP
                USING ERRCODE = 'insufficient_privilege';
        END;
        $$ LANGUAGE plpgsql
        "#
    )
    .statement()
    .await?;
    // The owner is exempt from `REVOKE ... FROM PUBLIC` in `..._expand_gfc_schema`
    // and the app connects as the owner, so a trigger enforces the rule for every
    // role short of one that drops or disables the trigger itself.
    db::query!(
        tx,
        r#"
        DO $$
        DECLARE
            target text;
        BEGIN
            FOREACH target IN ARRAY ARRAY[
                'presence_observations', 'transparency_log', 'rejected_observations',
                'custody_receipts', 'revocation_lists', 'audit_log'
            ] LOOP
                EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', target || '_append_only', target);
                EXECUTE format(
                    'CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON %I '
                    'FOR EACH ROW EXECUTE FUNCTION gfc_reject_append_only_change()',
                    target || '_append_only', target
                );
            END LOOP;
        END
        $$
        "#
    )
    .statement()
    .await?;

    Ok(())
}
