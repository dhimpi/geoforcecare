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
  "trip_id": [/* 16 byte */],      // wajib untuk hiker, dilarang untuk krb_resident
  "booking_token": "…"             // hiker tanpa operator: token dari trips/register
}
```

Siapa yang boleh mengaktifkan:

- **Operator** (`Authorization: Bearer <GFC_ADMIN_TOKEN>`) untuk kedua `kind`,
  mis. di basecamp. Header yang ada tetapi salah → `401`/`403`, dan **tidak
  pernah** jatuh ke jalur `booking_token`.
- **Perangkat pendaki sendiri** dengan `booking_token` trip-nya. Tanpa
  kredensial → `401`; token salah → `403`.
- `krb_resident` hanya lewat operator (`401` tanpa `Authorization`).

`device_id` yang sudah ada hanya bisa diaktifkan ulang dengan kunci P-256,
`kind`, dan `trip_id` yang sama, dan belum dicabut; selain itu `409` tanpa
mengubah apa pun.

`POST /api/v1/gfc/trips/register` wajib token operator (`401`/`403`), menolak
`trip_id` yang sudah terdaftar (`409`, trip lama tidak ditimpa dan status
cabutnya tidak direset), dan mengembalikan `booking_token` **sekali**; server
hanya menyimpan SHA-256-nya.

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
  "signer_public_key_hex": "1f0b…",       // kunci Ed25519 penanda tangan SignedAlert (bukan kunci akar)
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

## Data resmi pada `booking/check`, `headcount`, dan `alerts/issue`

Mode LIVE hanya memakai data MAGMA apa adanya (CLAUDE.md §2.2, §10.2):

| Endpoint | LIVE | SIMULASI |
|---|---|---|
| `POST /v1/gfc/booking/check`, `POST /v1/gfc/headcount` | `volcano_code` wajib (`400` bila kosong). Level, rekomendasi (VAR), dan titik puncak diambil dari poller MAGMA byte-for-byte; kode tak dikenal → `404`; belum ada data atau poller berjalan SIMULASI → `503`; data MAGMA tanpa rekomendasi/koordinat → `422`. `recommendation_text` dari klien ditolak (`400`). | Teks dari klien atau contoh bawaan pada kawah demo, berlabel `SIMULATION_SOURCE` + `watermark: "SIMULASI"`. |
| `POST /v1/gfc/alerts/issue` | `level_text`, `recommendation_text`, `source`, `gfc_fetched_at` diisi server dari MAGMA; `gfc_signed_at` = jam server. Bila klien mengirim teks yang berbeda satu byte pun dari MAGMA → `422`. | `level_text` + `recommendation_text` wajib; `source` selalu `SIMULATION_SOURCE` (nama sumber resmi → `400`); `gfc_fetched_at`/`gfc_signed_at` boleh dikirim untuk replay. |

`headcount` menghitung dari `presence_current` mode yang diminta saja, tanpa
pendaki sintetis. Respons `booking/check` dan `headcount` memuat `attribution`:
untuk LIVE berisi `volcano_code`, `level_text`, `level_date` (Tanggal berlaku,
apa adanya), `recommendation_kind`, `recommendation_published`,
`recommendation_notice_number`, `source`, `disclaimer`, `fetched_at`, `stale`,
`stale_label`.

Keterbatasan yang diketahui: `magma_published_at` pada `alerts/issue` LIVE
masih diisi admin (u64), karena tanggal MAGMA hanya tersedia sebagai teks dan
tidak ditafsirkan ulang menjadi timestamp.

## Revokasi, penerbitan ulang alert, dan tabel append-only

- `POST /api/v1/gfc/revocations/publish` menerbitkan daftar **kumulatif**: ID di
  request digabung dengan semua ID dari daftar terakhir, karena ingest dan `/sync`
  hanya membaca daftar terbaru. Revokasi tidak pernah dibatalkan oleh daftar yang
  lebih baru. Penerbit diserialisasi dengan kunci tabel. `seq_no` eksplisit yang
  lebih kecil dari nomor berikutnya dijawab `409`. Trip dan perangkat yang dicabut
  juga ditandai di `trips.revoked` dan `devices.revoked_at`, sehingga trip itu
  tidak bisa mengaktifkan perangkat baru (`403`).
- `POST /api/v1/gfc/alerts/issue` dengan `alert_id` yang sudah ada dijawab `409`
  tanpa menulis apa pun: tidak ada entri `AlertSigned` baru, dan `/sync` tetap
  menyajikan alert yang tersimpan. Alert baru harus memakai `alert_id` baru.
- `presence_observations`, `transparency_log`, `rejected_observations`,
  `custody_receipts`, `revocation_lists`, dan `audit_log` menolak `UPDATE` dan
  `DELETE` lewat trigger (migrasi `2026_12_13_000001`). `REVOKE ... FROM PUBLIC`
  saja tidak cukup karena aplikasi terhubung sebagai pemilik tabel. Pemilik
  tabel tetap bisa melepas trigger; role terpisah untuk migrasi dan aplikasi
  adalah langkah produksi yang belum dibuat.
- Penolakan rekaman unik per `(bundle_digest, record_index)`: unggahan ulang
  bundel yang sama tidak menambah penghitung di halaman Audit.
- Log transparansi: setiap append mengunci tabel sampai transaksi selesai, dan
  `UNIQUE (prev_hash)` menolak cabang, sehingga dua penulis bersamaan tidak bisa
  membuat rantai bercabang.

## Rate limit dan batas body

Semua route di `apps/web/src/routes/api.rs` di-throttle per IP klien. Setiap
kelompok punya bucket sendiri agar kuota satu kelompok tidak menghabiskan yang
lain:

| Kelompok | Route | Batas | Batas body |
|---|---|---|---|
| status | `/version`, `/v1/gfc/status` | 60/menit | — |
| publik inti | `booking/check`, `headcount`, `bundles`, `sync` | 120/menit (kuota bersama) | 64 KB; bundel 256 KB |
| registrasi | `trips/register` | 60/menit | 16 KB |
| alat publik | `ews/reassemble`, `alerts/verify` | 60/menit | 16 KB / 64 KB |
| baca alert | `alerts/active`, `alerts/{id}/fragments` | 120/menit | — |
| aktivasi | `devices/activate` | 30/menit | 16 KB |
| live | `live/status` | 120/menit | — |
| audit | `audit/log` | 30/menit | — |
| admin | `alerts/issue`, `revocations/publish` | 30/menit | 64 KB |
| ML | `ml/health` | 60/menit | — |
| prakiraan baterai | `battery/forecast` | 20/menit per IP, dan 120/menit untuk semua klien bersama (inferensi model di CPU server) | 64 KB (riwayat ≤ 512 titik) |

Melewati batas → `429`; body terlalu besar → `413`.

## `GET /api/v1/gfc/live/status`

Status MAGMA **apa adanya** untuk halaman Live, dibaca dari `MagmaHub` (cache
worker MAGMA, ADR-0004). Publik, tanpa autentikasi.

- `503` + `{"ok":false,"error":"data MAGMA belum tersedia"}` selama belum ada
  jawaban pertama. Tidak pernah mengarang data.
- `200` memuat `ok`, `mode` (`LIVE`|`SIMULASI`), `source`
  ("MAGMA Indonesia, PVMBG"), `disclaimer` ("Bukan kanal peringatan resmi
  PVMBG"), `fetched_at`, `stale`, `stale_label` ("mungkin tidak terkini" bila
  basi), `labels.level_date` ("Tanggal berlaku"), `recommendations` (waktu ambil
  + tanda basi VAR), dan `volcanoes` (level/rekomendasi verbatim per gunung).
- `level_date` ditampilkan apa adanya dengan label "Tanggal berlaku" — istilah
  MAGMA sendiri (judul endpoint resmi "Tingkat Aktivitas Gunung Api dan Tanggal
  Berlaku") — tanpa tafsiran tambahan seperti "berlaku sejak" atau "tanggal
  laporan terakhir" (KTK §8.3). Rekomendasi tampil terpisah dengan `kind`,
  tanggal publikasi, dan nomor laporannya sendiri (ADR-0004 §3.2).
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
  dan mengembalikan `{ "ok": true, "available": bool, "status": "SERVING"|"UNAVAILABLE"|"DISABLED"|"TIMEOUT", "models": [...] }`.
  Path socket dan teks galat mentah hanya ditulis ke log server, tidak dikirim ke klien.
- `POST /api/v1/gfc/battery/forecast`: menerima `history` eksplisit atau `trip_id` heks 32-karakter
  untuk memuat observasi terverifikasi dari `presence_observations` yang terisolasi oleh `mode`
  (`LIVE`|`SIMULASI`, bawaan `SIMULASI`), beserta `planned_duty_modes` (`0..5`) atau
  `planned_duty_mode_names` (`Camp`, `Trek`, `Burst`, `Siaga`, `Cadangan`, `Gateway`) dan
  `horizon_minutes`.
  - **Autentikasi:** prakiraan dari `history` yang dikirim klien sendiri bersifat publik. Memuat
    riwayat trip dari ledger (`trip_id` tanpa `history`) adalah data posko, sehingga wajib
    `Authorization: Bearer <GFC_ADMIN_TOKEN>` (tanpa header `401`, token salah `403`).
  - **Riwayat dari ledger:** satu titik per `beacon_id` (penerimaan paling awal), karena beacon yang
    sama dari banyak relay adalah satu momen baterai; batas 512 titik berlaku setelah dedup. Baris
    tanpa `status_bits` hasil dekripsi dilewati (flag relay bukan status beacon).
  - Galat database dijawab `500` dengan pesan umum; detailnya hanya di log server.
  Bila layanan ML/UDS tidak terjangkau, server mengembalikan estimasi aturan
  linier deterministik dengan `fallback: true`, `ml_available: false`, dan `model: "linear-fallback"`.
