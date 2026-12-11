use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // 1. Perluas tabel trips: mode LIVE/SIMULASI, kunci perangkat, jalur, status.
    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS mode VARCHAR(16) NOT NULL DEFAULT 'SIMULASI' CHECK (mode IN ('LIVE', 'SIMULASI'))"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS device_key BYTEA CHECK (device_key IS NULL OR octet_length(device_key) = 16)"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS mountain_id VARCHAR(128)"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS booking_token VARCHAR(128)"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS status VARCHAR(32) NOT NULL DEFAULT 'active'"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS planned_route GEOMETRY(LineString, 4326)"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE trips ADD COLUMN IF NOT EXISTS closed_at TIMESTAMPTZ"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_trips_mode_epoch ON trips (mode, epoch_end)"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_trips_planned_route ON trips USING GIST (planned_route)"
    )
    .statement()
    .await?;

    // 2. Perluas presence_observations dengan kolom protokol & mode.
    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS mode VARCHAR(16) NOT NULL DEFAULT 'SIMULASI' CHECK (mode IN ('LIVE', 'SIMULASI'))"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS seg_no INTEGER"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS seg_offset SMALLINT"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS status_bits SMALLINT"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS verified BOOLEAN NOT NULL DEFAULT TRUE"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "ALTER TABLE presence_observations ADD COLUMN IF NOT EXISTS reject_reason TEXT"
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_presence_observations_mode_trip_time ON presence_observations (mode, trip_id, rx_time DESC)"
    )
    .statement()
    .await?;

    // 3. Tabel perangkat terdaftar (kredensial P-256 + sertifikat wilayah).
    db::query!(
        tx,
        r#"
        CREATE TABLE IF NOT EXISTS devices (
            id BYTEA PRIMARY KEY CHECK (octet_length(id) = 16),
            kind VARCHAR(16) NOT NULL,
            public_key BYTEA NOT NULL CHECK (octet_length(public_key) = 65),
            cert_json JSONB NOT NULL,
            region_id VARCHAR(128) NOT NULL,
            trip_id BYTEA REFERENCES trips(trip_id) ON DELETE CASCADE,
            activated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            revoked_at TIMESTAMPTZ
        )
        "#
    )
    .statement()
    .await?;

    // 4. Proyeksi keadaan terkini per trip (dapat di-upsert).
    db::query!(
        tx,
        r#"
        CREATE TABLE IF NOT EXISTS presence_current (
            trip_id BYTEA PRIMARY KEY REFERENCES trips(trip_id) ON DELETE CASCADE,
            mode VARCHAR(16) NOT NULL CHECK (mode IN ('LIVE', 'SIMULASI')),
            last_seen BIGINT NOT NULL,
            last_geom GEOMETRY(Point, 4326),
            seg_no INTEGER,
            seg_offset SMALLINT,
            battery_level SMALLINT,
            flags SMALLINT,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_presence_current_geom ON presence_current USING GIST (last_geom)"
    )
    .statement()
    .await?;

    // 5. Zona resmi hasil parse rekomendasi MAGMA (teks asli tetap disimpan).
    db::query!(
        tx,
        r#"
        CREATE TABLE IF NOT EXISTS zones (
            id UUID PRIMARY KEY,
            mode VARCHAR(16) NOT NULL CHECK (mode IN ('LIVE', 'SIMULASI')),
            source VARCHAR(128) NOT NULL,
            volcano_code VARCHAR(16),
            level_text TEXT,
            recommendation_text TEXT,
            geom GEOMETRY(MultiPolygon, 4326),
            parse_confidence VARCHAR(32) NOT NULL,
            magma_published_at BIGINT,
            fetched_at BIGINT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_zones_geom ON zones USING GIST (geom)"
    )
    .statement()
    .await?;

    // 6. Log transparansi append-only berantai hash.
    db::query!(
        tx,
        r#"
        CREATE TABLE IF NOT EXISTS transparency_log (
            seq BIGSERIAL PRIMARY KEY,
            prev_hash BYTEA NOT NULL CHECK (octet_length(prev_hash) = 32),
            entry JSONB NOT NULL,
            entry_hash BYTEA NOT NULL CHECK (octet_length(entry_hash) = 32),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    // 7. Terima kasih kustodi dapat menyimpan device_id penanda tangan.
    db::query!(
        tx,
        "ALTER TABLE custody_receipts ADD COLUMN IF NOT EXISTS device_id BYTEA CHECK (device_id IS NULL OR octet_length(device_id) = 16)"
    )
    .statement()
    .await?;

    // 8. Rekaman yang ditolak (append-only) untuk penghitung Audit.
    db::query!(
        tx,
        r#"
        CREATE TABLE IF NOT EXISTS rejected_observations (
            id BIGSERIAL PRIMARY KEY,
            bundle_digest BYTEA NOT NULL CHECK (octet_length(bundle_digest) = 32),
            record_index INTEGER NOT NULL,
            observation_id BYTEA NULL CHECK (observation_id IS NULL OR octet_length(observation_id) = 16),
            reason TEXT NOT NULL,
            mode VARCHAR(16) NOT NULL CHECK (mode IN ('LIVE', 'SIMULASI')),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(
        tx,
        "CREATE INDEX IF NOT EXISTS idx_rejected_observations_mode_reason ON rejected_observations (mode, reason)"
    )
    .statement()
    .await?;

    // 9. Kunci append-only untuk role aplikasi pada tabel ledger & audit.
    db::query!(
        tx,
        "REVOKE UPDATE, DELETE ON presence_observations, transparency_log, rejected_observations, custody_receipts FROM PUBLIC"
    )
    .statement()
    .await?;

    Ok(())
}
