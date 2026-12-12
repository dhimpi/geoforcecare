use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // 1. Perangkat masyarakat KRB tidak terikat perjalanan: trip_id boleh NULL.
    //    Foreign key tetap berlaku ketika trip_id terisi (ON DELETE CASCADE).
    db::query!(tx, "ALTER TABLE devices ALTER COLUMN trip_id DROP NOT NULL")
        .statement()
        .await?;

    // 2. Batas peran yang tegas di level database:
    //    - kind = 'krb_resident'  -> trip_id harus NULL
    //    - kind lainnya (hiker)  -> trip_id wajib terisi
    //    Constraint dibuat ulang agar migrasi idempoten bila dijalankan ulang.
    db::query!(
        tx,
        "ALTER TABLE devices DROP CONSTRAINT IF EXISTS devices_role_trip_check"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        r#"
        ALTER TABLE devices ADD CONSTRAINT devices_role_trip_check CHECK (
            (kind = 'krb_resident' AND trip_id IS NULL)
            OR (kind <> 'krb_resident' AND trip_id IS NOT NULL)
        )
        "#
    )
    .statement()
    .await?;

    Ok(())
}
