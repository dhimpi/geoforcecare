# Kontrak API — `GET /api/v1/gfc/sync`

Dokumen ini mengikat bentuk respons `/v1/gfc/sync` agar server GFC dan klien
(Android, pemancar EWS) dapat diverifikasi terhadap kontrak yang sama. Bukti
otomatis: `apps/web/tests/sync_contract.rs`. Skema mesin: `apps/web/openapi.yaml`.

## Peran perangkat & operator

Kontrak backend memisahkan **peran seluler** (klien) dari **peran operator
dashboard**. Backend tidak membedakan operator BPBD dan Basecamp Pendakian:
keduanya memakai token admin yang sama (`GFC_ADMIN_TOKEN`) untuk endpoint
administratif (`alerts/issue`, `revocations/publish`). Pemisahan BPBD vs
Basecamp adalah tanggung jawab lapisan sesi/RBAC dashboard, bukan perbedaan
kontrak HTTP.

### Peran seluler (`POST /devices/activate`)

| `kind` | Terikat trip? | Perilaku |
|---|---|---|
| `hiker` (default bila `kind` tidak dikirim) | Ya, `trip_id` wajib | Memancarkan beacon 13 byte dan dapat menjadi relay bundel 27 byte. `trip_id` hilang → `400`; trip tidak terdaftar → `404`; trip dicabut → `403`. |
| `krb_resident` | Tidak (`trip_id` harus kosong) | Menerima payload EWS ringkas 77 byte lewat `/sync` dan menjadi **node relay** bundel 27 byte milik pendaki. Tidak memancarkan beacon trip. `trip_id` terisi → `400`. |

Nilai `kind` di luar `hiker`/`krb_resident` → `400`. Perangkat hasil aktivasi
(kedua peran) dapat memanggil `GET /v1/gfc/sync` dengan tanda tangan P-256 dan
mengunggah bundel ke `POST /v1/gfc/bundles`; sertifikat wilayah yang diterbitkan
server yang menjadi acuan `relay_cert_json`.

## POST /api/v1/gfc/devices/activate

```jsonc
{
  "device_id": [/* 16 byte */],
  "p256_public_key": [/* 65 byte, titik P-256 tak terkompresi */],
  "kind": "hiker",                // "hiker" (default) | "krb_resident"
  "trip_id": [/* 16 byte */]       // wajib untuk hiker, dilarang untuk krb_resident
}
```

Respons `200`: `{ "ok": true, "device_id": [...], "trip_id": [...] | null,
"region_id": "tn-semeru", "kind": "hiker" | "krb_resident", "cert": {DeviceCert} }`.
Untuk `krb_resident`, `trip_id` bernilai `null` dan kolom `devices.trip_id` di
database juga `NULL` (dijaga `CHECK` di migrasi `..._allow_krb_resident_devices_without_trip`).

## Autentikasi

Perangkat harus sudah aktivasi (lihat `POST /v1/gfc/devices/activate`) dan
menandatangani permintaan dengan kunci ECDSA P-256-nya:

| Header | Isi |
|---|---|
| `X-GFC-Device-Id` | ID perangkat, 16 byte heksadesimal (32 karakter). |
| `X-GFC-Timestamp` | Unix detik; selisih terhadap jam server ≤ 300 detik. |
| `X-GFC-Signature` | ECDSA P-256 (DER, heks) atas `b"GFC/v1/sync" ‖ device_id(16) ‖ timestamp_u64_be(8)`. |

Respons non-200: `401` tanpa tanda tangan/skew di luar batas/tanda tangan salah,
`403` perangkat belum aktivasi atau sertifikat tidak valid.

## Mode

Mode aktif adalah **konfigurasi server** (`GFC_OPERATING_MODE`, default
`SIMULASI`; `LIVE` harus disetel eksplisit). Parameter kueri `mode` **diabaikan**:
klien tidak dapat mempromosikan dirinya ke `LIVE`. Kueri opsional yang dikenal
hanya `volcano_code` (filter alert).

## Bentuk respons (HTTP 200)

Bentuk JSON **identik** antara `LIVE` dan `SIMULASI`: kunci, tipe nilai, dan
urutan field sama — hanya nilai `mode` dan isi data yang berbeda. Array kosong
selalu `[]`, tidak pernah `null` atau dihilangkan.

```jsonc
{
  "ok": true,
  "server_time": 1797049634,           // Unix detik, satu sumber jam server
  "mode": "SIMULASI",                  // "LIVE" | "SIMULASI"
  "active_alerts": [                   // SignedAlert apa adanya (teks verbatim)
    {
      "alert_id": "alert-1",
      "mode": "SIMULASI",
      "source": "MAGMA Indonesia, PVMBG",
      "volcano_code": "MAR",
      "level_text": "Level II (Waspada)",
      "recommendation_text": "…",
      "magma_published_at": 1797049000,
      "gfc_fetched_at": 1797049000,
      "gfc_signed_at": 1797049000,
      "ttl_secs": 3600,
      "zone_ref": "zone-active-primary",
      "signature": [/* 64 byte Ed25519 */]
    }
  ],
  "ews_fragments": [                   // Tepat 7 fragmen 11 byte per alert
    {
      "alert_id": "alert-1",
      "fragment_len": 11,
      "fragments": ["…11 byte heks", "…", "…", "…", "…", "…", "…"]
    }
  ],
  "revocation": {
    "seq_no": 1,                       // null bila belum ada daftar revokasi
    "list": {                          // RevocationList bertanda tangan, atau null
      "seq_no": 1,
      "published_at": 1797049000,
      "revoked_device_ids": [[/*16 byte*/]],
      "revoked_trip_ids": [],
      "signature": [/* 64 byte */]
    },
    "device_status": "ok",             // "ok" | "revoked", dihitung dari identitas perangkat
    "device_id_hex": "d1d1…"
  },
  "hazard_zones": [],                  // Definisi zona aktif untuk mode ini (repository zones)
  "regions": [
    {
      "region_id": "tn-semeru",
      "region_cert": { /* RegionKeyCert */ },
      "root_public_key_hex": "d04a…"
    }
  ],
  "graph_version": null                // Selalu null sampai graf jalur dirilis
}
```

Field `graph_version` **selalu `null`** sampai sebuah graf jalur benar-benar
dirilis. Skema saat ini tidak menyimpan versi graf, jadi server melaporkan `null`
dengan jujur daripada mengarang nilai. Ketika tabel graf jalur ada kelak, field
ini baru boleh berisi versi bilangan bulat.

### Jaminan

- `active_alerts` hanya berisi alert `mode` server dan belum kedaluwarsa pada
  `server_time` (`gfc_signed_at + ttl_secs >= server_time`). Alert mode lain
  tidak pernah muncul.
- Urutan deterministik: `gfc_signed_at` menurun, lalu `alert_id` menaik.
- `ews_fragments` memuat tepat satu entri per alert di `active_alerts`, berurutan
  `idx 0..6`, masing-masing 11 byte; dirangkai menjadi payload EWS 77 byte yang
  diverifikasi terhadap kunci otoritas (lihat ADR-0005).
- `revocation.device_status` dihitung dari identitas perangkat terautentikasi
  (status `revoked` di DB, atau cocok dengan `revoked_device_ids` /
  `revoked_trip_ids` pada daftar revokasi terbaru) — bukan dari parameter bebas.
  Perangkat tercabut tetap menerima `200` agar mengetahui status kepercayaannya.

## `GET /api/v1/gfc/live/status`

Status MAGMA **apa adanya** untuk halaman Live, dibaca dari `MagmaHub` (cache
worker MAGMA, ADR-0004). Publik, tanpa autentikasi.

- `503` + `{"ok":false,"error":"data MAGMA belum tersedia"}` selama belum ada
  jawaban pertama. Tidak pernah mengarang data.
- `200` memuat `ok`, `mode` (`LIVE`|`SIMULASI`), `source`
  ("MAGMA Indonesia, PVMBG"), `disclaimer` ("Bukan kanal peringatan resmi
  PVMBG"), `fetched_at`, `stale`, `stale_label` ("mungkin tidak terkini" bila
  basi), `recommendations` (waktu ambil + tanda basi VAR), dan `volcanoes`
  (level/rekomendasi verbatim per gunung).
- Bukti otomatis: `apps/web/tests/live_status.rs`.
- Skema mesin: `apps/web/openapi.yaml` (`/v1/gfc/live/status`).

### Perubahan kontrak

`GET /api/v1/gfc/live/volcanoes` **dihapus** dan digantikan endpoint di atas
agar hanya ada satu sumber status LIVE. Frontend dan worker harus memakai
`/v1/gfc/live/status`.

## `GET /api/v1/gfc/ml/health` & `POST /api/v1/gfc/battery/forecast`

Endpoint integrasi layanan ML baterai (`crates/gfc-rpc` → `ml/src/gfc_ml/server.py`,
model `rafiqalhaa/chronos2-battery-mesh`):

- `GET /api/v1/gfc/ml/health`: memeriksa `Health` gRPC melalui Unix socket (`GFC_ML_SOCKET`)
  dan mengembalikan `{ "ok": true, "available": bool, "status": "SERVING"|"UNAVAILABLE"|"DISABLED"|"TIMEOUT", "models": [...], "socket": "..." }`.
- `POST /api/v1/gfc/battery/forecast`: menerima `history` eksplisit atau `trip_id` heks 32-karakter
  untuk memuat observasi terverifikasi dari `presence_observations` yang terisolasi oleh `mode`
  (`LIVE`|`SIMULASI`, bawaan `SIMULASI`), beserta `planned_duty_modes` (`0..5`) atau
  `planned_duty_mode_names` (`Camp`, `Trek`, `Burst`, `Siaga`, `Cadangan`, `Gateway`) dan
  `horizon_minutes`. Bila layanan ML/UDS tidak terjangkau, server mengembalikan estimasi aturan
  linier deterministik dengan `fallback: true`, `ml_available: false`, dan `model: "linear-fallback"`.
