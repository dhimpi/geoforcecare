# PR — `dhimpi/trust-ledger-web`

Cabang: `dhimpi/trust-ledger-web` → `master`.
**Jangan di-merge otomatis**; deskripsi ini disiapkan untuk ditinjau manusia.

## Ringkasan

Melengkapi lapisan backend web GFC di atas persistensi PostgreSQL/PostGIS dan
akar kepercayaan sisi server:

- **Peringatan EWS ringkas 77 byte (ADR-0005).** `SignedAlert::ews_payload`
  menghasilkan 13-byte header (versi, tag mode, kode gunung, `alert_ref` =
  SHA-256(canonical_bytes)[..8]) + 64-byte tanda tangan Ed25519. Tujuh fragmen
  11 byte disimpan sekali di `alert_fragments` sehingga `/sync` dan pemancar EWS
  tidak menghitung ulang. Verifikasi FFI (`verify_ews_payload_ffi`,
  `alert_compact_ref`) memakai `canonical_bytes` Rust yang sama byte-per-byte.
- **Kontrak `/v1/gfc/sync`.** Bentuk JSON identik untuk LIVE dan SIMULASI:
  `server_time`, `mode` (dari `GFC_OPERATING_MODE`, **bukan** input klien),
  `active_alerts` (SignedAlert verbatim), `ews_fragments` (7×11 byte per alert),
  `revocation` (`seq_no`, `list`, `device_status`), `hazard_zones`, `regions`,
  `graph_version`. Array selalu `[]`; urutan `gfc_signed_at DESC, alert_id ASC`;
  alert mode lain dan yang kedaluwarsa tidak pernah muncul.
- **Ketahanan ingest bundel.** Uji offline 500 rekaman, penolakan per-rekaman,
  atribusi relay, dedup dua lapis, tanda terima custody + bukti inklusi Merkle,
  atomisitas transaksi, dan batas ukuran. Pemetaan error diperbaiki: bundel
  terlalu besar → 413, panjang bukan kelipatan 27 / bundel kosong → 400,
  kegagalan trust/revokasi tetap 403.

## Perubahan kontrak

- `GET /v1/gfc/sync`:
  - parameter kueri `mode` **dihapus dari kontrak** (diabaikan); mode dari
    konfigurasi server. Hanya `volcano_code` yang dikenali.
  - perangkat tercabut kini menerima `200` dengan `device_status: "revoked"`
    (sebelumnya `403`), agar perangkat mengetahui status kepercayaannya.
  - kunci array baru: `active_alerts`, `ews_fragments`, `revocation`, dan
    `regions` (bentuk lama `alerts` tidak lagi dipakai).
  - Dokumentasi: `docs/contracts/api.md`, `apps/web/openapi.yaml`.
- `POST /v1/gfc/bundles`: status error yang lebih tepat (413/400/403) dan
  penolakan bundel kosong 400.
- `POST /v1/gfc/alerts/issue` + `GET /v1/gfc/alerts/{id}/fragments`: menambah
  `ews_payload_hex`, `ews_fragments`, `ews_alert_ref`, `signer_public_key`.

## Skema / migrasi

Tidak ada migrasi baru di PR ini. Fragmen memakai tabel `alert_fragments` yang
sudah ada (`alert_id`, `frag_idx` 0–6, `payload` 11 byte).

## Risiko

- `K_device` masih diterima dari klien saat registrasi trip (kontrak lama);
  dicatat sebagai TODO migrasi ke `device_id` + master key.
- Worker MAGMA dari branch `rafiqalha/magma-web` sudah di-merge: satu-satunya
  endpoint status LIVE adalah `/live/status` (`MagmaHub`, data apa adanya +
  atribusi); endpoint lama `/live/volcanoes` dihapus agar tidak ada dua sumber.
  `503` bila data belum tersedia, tidak mengarang data.
- `crates/gfc-ffi/tests/cross_lang_vectors.rs` kini **baca-saja**: fixture committed
  `tests/vectors/ffi_cross_lang_v1.json` diverifikasi tanpa ditulis ulang, dan regenerasi
  dipindah ke generator `#[ignore]` (`just ffi-vectors`). Sebelum `940afcc`, test ini menulis
  ulang fixture dengan kunci P-256 acak sehingga working tree kotor setiap `cargo test`.

## Langkah verifikasi

```sh
docker compose up -d db
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/web && cargo test        # butuh DATABASE_URL + PGSSLMODE=disable
```

Test kunci: `apps/web/tests/sync_contract.rs`,
`apps/web/tests/bundle_offline.rs`, `apps/web/tests/api.rs`.

## Pesan koordinasi ke Rafiqalha (siap salin-tempel)

Halo Rafiq (@Rafiqalha), sebelum PR #1 (`dhimpi/trust-ledger-web` → `master`) di-merge dengan
**merge commit**, mohon:

1. **Review + approval formal** di PR #1 — GitHub masih mencatat `reviewDecision` kosong.
2. **Konfirmasi keputusan final teks level verbatim per-gunung** di
   `GET /api/v1/gfc/live/status`. Saat ini endpoint memakai `status-date` dari MAGMA dan
   menampilkannya sebagai "Tanggal berlaku".
   **Diputuskan (Rafiq, komentar PR #1, 12 Des 2026):** pertahankan label "Tanggal berlaku" —
   istilah dari MAGMA sendiri (dokumentasi resmi menamai `GET /api/v2/volcano/list/status-date`
   "Tingkat Aktivitas Gunung Api dan Tanggal Berlaku"). Tanggal tampil apa adanya, mis.
   "Tanggal berlaku: 2026-12-09", tanpa tafsiran tambahan seperti "berlaku sejak" atau
   "tanggal laporan terakhir" (KTK §8.3). Rekomendasi tampil terpisah dengan jenis, tanggal
   publikasi, dan nomor laporannya sendiri (ADR-0004 §3.2). `/live/status` kini menyertakan
   `labels.level_date = "Tanggal berlaku"` agar klien tidak mengarang label sendiri.

Tidak ada perubahan perilaku `gfc-magma` di luar integrasi `/live/status`; perubahan terbaru ada di
`apps/web` (kontrak `/sync`, ingest offline, fail-fast startup, isolasi test). CI PR #1 hijau pada
`b77380d`.

## Peringatan pembaruan `.env` lokal (siap salin-tempel)

Setelah PR #1 di-merge, `apps/web` akan **fail-fast saat boot** di luar `APP_ENV=testing` jika masih
memakai nilai uji bawaan repo. Setiap anggota tim wajib memperbarui `.env` lokal:

- Ganti `GFC_ROOT_SEED`, `GFC_REGION_SEED`, `GFC_RECEIPT_SEED`, dan `GFC_ADMIN_TOKEN` dengan nilai
  lokal/operator masing-masing; jangan memakai nilai seed/token uji yang tercatat di repo.
- Untuk test, tetap pakai `APP_ENV=testing` + `DATABASE_URL` ke `gfc_web_test` (`just test-db`),
  **bukan** DB dev `geoforcecare`.
- Ingat `cargo run -- migrate --force` juga mem-boot aplikasi, jadi ia menuntut trust anchor yang
  sama dengan server.
