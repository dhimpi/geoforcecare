use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // 1. Aktifkan ekstensi PostGIS untuk tipe geography(Point, 4326) & kueri radius
    db::query!(tx, "CREATE EXTENSION IF NOT EXISTS postgis")
        .statement()
        .await?;

    // 2. Tabel registrasi trip pendaki & rentang epoch aktif
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS trips (
            trip_id BYTEA PRIMARY KEY CHECK (octet_length(trip_id) = 16),
            volcano_code VARCHAR(16) NOT NULL,
            epoch_start BIGINT NOT NULL,
            epoch_end BIGINT NOT NULL CHECK (epoch_end >= epoch_start),
            revoked BOOLEAN NOT NULL DEFAULT FALSE,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    // 3. Tabel observasi kehadiran pendaki (27-byte BLE relay) dengan indeks spasial GIST
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS presence_observations (
            id BIGSERIAL PRIMARY KEY,
            packet_id BYTEA NOT NULL UNIQUE CHECK (octet_length(packet_id) = 16),
            beacon_id BYTEA NOT NULL CHECK (octet_length(beacon_id) = 16),
            trip_id BYTEA NOT NULL REFERENCES trips(trip_id) ON DELETE RESTRICT,
            relay_device_id BYTEA NOT NULL CHECK (octet_length(relay_device_id) = 16),
            rx_time BIGINT NOT NULL,
            location geography(Point, 4326) NOT NULL,
            rssi SMALLINT NOT NULL,
            flags SMALLINT NOT NULL,
            raw_record BYTEA NOT NULL CHECK (octet_length(raw_record) = 27),
            ingested_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(tx, 
        "CREATE INDEX IF NOT EXISTS idx_presence_observations_geog ON presence_observations USING GIST (location)"
    )
    .statement()
    .await?;

    db::query!(tx, 
        "CREATE INDEX IF NOT EXISTS idx_presence_observations_trip_time ON presence_observations (trip_id, rx_time DESC)"
    )
    .statement()
    .await?;

    // 4. Tabel tanda terima kriptografis (CustodyReceipt Merkle)
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS custody_receipts (
            id BIGSERIAL PRIMARY KEY,
            bundle_digest BYTEA NOT NULL UNIQUE CHECK (octet_length(bundle_digest) = 32),
            relay_device_id BYTEA NOT NULL CHECK (octet_length(relay_device_id) = 16),
            batch_seq BIGINT NOT NULL,
            merkle_root BYTEA NOT NULL CHECK (octet_length(merkle_root) = 32),
            accepted_count INTEGER NOT NULL CHECK (accepted_count >= 0),
            issued_at BIGINT NOT NULL,
            signature BYTEA NOT NULL CHECK (octet_length(signature) = 64),
            receipt_json JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    // 5. Tabel peringatan dini bertanda tangan Ed25519 (SignedAlert) & 7x11 fragmen BLE
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS signed_alerts (
            alert_id VARCHAR(128) PRIMARY KEY,
            mode VARCHAR(16) NOT NULL CHECK (mode IN ('LIVE', 'SIMULASI')),
            source VARCHAR(128) NOT NULL,
            volcano_code VARCHAR(16) NOT NULL,
            level_text TEXT NOT NULL,
            recommendation_text TEXT NOT NULL,
            magma_published_at BIGINT NOT NULL,
            gfc_fetched_at BIGINT NOT NULL,
            gfc_signed_at BIGINT NOT NULL,
            ttl_secs BIGINT NOT NULL CHECK (ttl_secs > 0),
            zone_ref VARCHAR(128) NOT NULL,
            signature BYTEA NOT NULL CHECK (octet_length(signature) = 64),
            signed_alert_json JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(tx, 
        "CREATE INDEX IF NOT EXISTS idx_signed_alerts_mode_volcano ON signed_alerts (mode, volcano_code, gfc_signed_at DESC)"
    )
    .statement()
    .await?;

    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS alert_fragments (
            alert_id VARCHAR(128) NOT NULL REFERENCES signed_alerts(alert_id) ON DELETE CASCADE,
            frag_idx SMALLINT NOT NULL CHECK (frag_idx BETWEEN 0 AND 6),
            payload BYTEA NOT NULL CHECK (octet_length(payload) = 11),
            PRIMARY KEY (alert_id, frag_idx)
        )
        "#
    )
    .statement()
    .await?;

    // 6. Tabel daftar pencabutan monotonik dengan trigger anti-downgrade
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS revocation_lists (
            version BIGINT PRIMARY KEY CHECK (version >= 1),
            published_at BIGINT NOT NULL,
            revocation_json JSONB NOT NULL,
            signature BYTEA NOT NULL CHECK (octet_length(signature) = 64),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(tx, 
        r#"
        CREATE OR REPLACE FUNCTION enforce_monotonic_revocation_version()
        RETURNS TRIGGER AS $$
        DECLARE
            max_ver BIGINT;
        BEGIN
            SELECT COALESCE(MAX(version), 0) INTO max_ver FROM revocation_lists;
            IF NEW.version <= max_ver THEN
                RAISE EXCEPTION 'revocation version % must be strictly greater than current max %', NEW.version, max_ver;
            END IF;
            RETURN NEW;
        END;
        $$ LANGUAGE plpgsql
        "#
    )
    .statement()
    .await?;

    db::query!(tx, "DROP TRIGGER IF EXISTS trg_revocation_lists_monotonic ON revocation_lists")
        .statement()
        .await?;

    db::query!(tx, 
        r#"
        CREATE TRIGGER trg_revocation_lists_monotonic
            BEFORE INSERT ON revocation_lists
            FOR EACH ROW
            EXECUTE FUNCTION enforce_monotonic_revocation_version()
        "#
    )
    .statement()
    .await?;

    // 7. Tabel status polling MAGMA & log audit penerbitan/persetujuan
    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS magma_poll_state (
            volcano_code VARCHAR(16) PRIMARY KEY,
            last_content_hash BYTEA NOT NULL CHECK (octet_length(last_content_hash) = 32),
            last_level_text TEXT NOT NULL,
            last_polled_at BIGINT NOT NULL,
            last_published_alert_id VARCHAR(128) NULL REFERENCES signed_alerts(alert_id) ON DELETE SET NULL,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    db::query!(tx, 
        r#"
        CREATE TABLE IF NOT EXISTS audit_log (
            id BIGSERIAL PRIMARY KEY,
            actor VARCHAR(128) NOT NULL,
            action VARCHAR(64) NOT NULL,
            mode VARCHAR(16) NOT NULL CHECK (mode IN ('LIVE', 'SIMULASI', 'SYSTEM')),
            target_id VARCHAR(128) NULL,
            details JSONB NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )
        "#
    )
    .statement()
    .await?;

    Ok(())
}
