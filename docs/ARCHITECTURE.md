# Arsitektur GeoForceCare (GFC)

> GFC adalah **infrastruktur kehadiran** — protokol, akar kepercayaan, ledger, dan mesin
> keterpaparan — bukan sekadar aplikasi. Semua UI hanyalah klien dari ledger yang sama.
> "Menjadi sistem, bukan sistem untuk sistem."

## 1. Tiga lapis

```
┌──────────────────────────────── KLIEN ────────────────────────────────┐
│ Pendaki (Android)   Warga KRB   Posko SAR/BPBD   Booking/asuransi (mock AKTN) │
│            apps/web: Live · Posko · Booking · Audit · Evaluasi · Simulasi      │
└───────────────────────────────────┬───────────────────────────────────┘
                                    │ HTTPS (TLS 1.3) · Inertia/JSON
┌──────────────────────────────── INTI (crates/) ────────────────────────┐
│ Protokol        gfc-protocol  beacon 13 byte, KDF, ID berotasi, rekaman observasi │
│ Akar kepercayaan gfc-trust    Ed25519, sertifikat perangkat, pencabutan,          │
│                               log transparansi, SignedAlert                       │
│ Ledger kehadiran gfc-ledger   ingest bundel, verifikasi, dedup, tanda terima Merkle │
│ Mesin keterpaparan gfc-exposure zona resmi, R*-tree, cek rute, headcount          │
│ Adapter          gfc-magma    MAGMA (backend saja): guard login, cache, atribusi  │
│                  gfc-rpc ──── gRPC/UDS ──── ml/ (Python): baterai, posisi,        │
│                                              perjumpaan, respons, anomali         │
└───────────────────────────────────┬───────────────────────────────────┘
                                    │ unggah batch bertanda tangan saat ada sinyal
┌──────────────────────────────── JARINGAN ─────────────────────────────┐
│ Mesh ponsel BLE (DTN): beacon 13 byte + tukar bundel GATT, spray-and-wait │
│ Pendaki yang turun = data mule · Ponsel petugas pos = gateway              │
│ Bearer opsional (roadmap, BUKAN fitur jadi): satelit/LoRa/tag               │
└────────────────────────────────────────────────────────────────────────┘
```

Prinsip jaringan: tanpa hardware tambahan dan tanpa ketergantungan pihak ketiga komersial.

## 2. Empat pilar EWS (kerangka Early Warnings for All)

| Pilar | Pemilik | Peran GFC |
|---|---|---|
| 1. Pengetahuan risiko | GFC | Cek rute vs zona resmi saat booking; peta keterpaparan dinamis |
| 2. Pemantauan & prakiraan | **PVMBG** | Status & rekomendasi MAGMA dipakai **apa adanya**; GFC tidak punya model gunung |
| 3. Diseminasi | GFC | Peringatan bertanda tangan menyebar lewat mesh ke jalur tanpa sinyal |
| 4. Kesiapan respons | GFC | Headcount seketika; siapa bergerak/diam → prioritas SAR |

## 3. Aliran data

1. **Booking (Pilar 1).** Klien booking → `POST /api/v1/booking/check` → `gfc-exposure::route_exposure`
   terhadap zona resmi (teks MAGMA asli selalu ikut tampil). Rute menembus zona → peringatan sebelum naik.
2. **Aktivasi.** Ponsel membuat key pair ECDSA P-256 di Android Keystore → `POST /api/v1/devices/activate`
   dengan token booking (bukan NIK). Server menurunkan `K_trip` dari master perangkat (HKDF; tidak disimpan)
   dan menerbitkan sertifikat ringkas bertanda tangan kunci wilayah.
3. **Di jalur.** Ponsel mengiklankan beacon 13 byte (pseudonim berotasi tiap 15 menit, payload terenkripsi,
   MAC 40 bit). Ponsel lain menyimpan setiap beacon yang terdengar sebagai rekaman observasi 27 byte di
   bundle store DTN dan saling bertukar bundel saat berjumpa.
4. **Unggah.** Ponsel yang mendapat sinyal (atau gateway pos) mengunggah batch bertanda tangan ke
   `POST /api/v1/bundles`. `gfc-ledger` memverifikasi (pseudonim → trip, MAC constant-time, jendela epoch,
   dedup, kewajaran), menulis tabel append-only, memperbarui `presence_current`, dan mengembalikan tanda
   terima Merkle bertanda tangan. Ponsel baru menghapus bundel setelah tanda terima valid (custody transfer).
5. **Peringatan (Pilar 3).** `gfc-magma` mengambil status/rekomendasi (cache ≥ 3 s, login ≤ 1×/jam) →
   `gfc-trust` menandatangani `SignedAlert` berisi teks resmi **verbatim** + atribusi + TTL → disebar lewat
   `GET /api/v1/sync` dan mesh. Ponsel menolak peringatan yang tanda tangannya tidak valid atau kedaluwarsa.
6. **Respons (Pilar 4).** Posko melihat headcount per zona, awan probabilitas posisi (`ml/position`),
   non-responder (`ml/response`), dan prakiraan baterai (`ml/battery`).

## 4. Aturan dependensi antar-crate

```
gfc-protocol   ← tidak bergantung crate GFC lain (no_std)
gfc-trust      ← gfc-protocol
gfc-ledger     ← gfc-protocol, gfc-trust
gfc-exposure   ← (geo, rstar) — tidak bergantung ledger
gfc-magma      ← (reqwest/serde) — tidak bergantung crate GFC lain
gfc-rpc        ← (tonic) + proto/
gfc-ffi        ← gfc-protocol (+ bagian verifikasi gfc-trust)
gfc-sim        ← gfc-protocol, gfc-trust
apps/web       ← semua crate di atas lewat path dependency
```

Tidak ada crate di `crates/` yang mengimpor apa pun dari `apps/web`. Logika inti tidak tahu framework
web apa pun; bila spike Laravel Rust gagal, hanya kulitnya yang diganti (`apps/web-axum`).

## 5. LIVE vs SIMULASI

- Kolom `mode` (`'LIVE'|'SIMULASI'`) wajib di semua tabel yang relevan (`trips`, `observations`,
  `presence_current`, `zones`, `signed_alerts`).
- Query LIVE **tidak pernah** membaca baris SIMULASI dan sebaliknya — dijaga oleh test.
- `SignedAlert` membawa `mode` di dalam payload bertanda tangan, sehingga peringatan SIMULASI tidak bisa
  dinaikkan menjadi LIVE tanpa merusak tanda tangan.
- UI SIMULASI selalu memakai watermark dan zona sintetis berlabel. Mode LIVE hanya menampilkan data MAGMA
  apa adanya; tidak ada status "hasil GFC".

## 6. Status implementasi (12 Des 2026)

| Komponen | Status |
|---|---|
| `gfc-protocol` | **Selesai**: codec beacon v1, KDF, pseudonim, rekaman observasi 27 byte + ID, pembungkus BLE; test vector, proptest, target fuzz, benchmark |
| `gfc-trust` | **Selesai**: Ed25519 akar/wilayah, sertifikat perangkat P-256, revokasi monoton, log transparansi + STH + `verify_chain`, `SignedAlert` Ed25519 (mode + TTL) |
| `gfc-ledger` | **Selesai**: ingest 27 byte, dedup, `CustodyReceipt` Merkle, alasan penolakan; `AcceptedObservation` kini membawa `beacon_id`/`raw_record`/`status_bits` untuk persistensi |
| `gfc-exposure` | **Selesai**: zona resmi, keterpaparan rute, headcount terisolasi per mode |
| `proto/` + `gfc-rpc` | Kontrak (`DutyMode`, `BatteryPoint`, `BatteryForecast` dll.) + stub tonic terbangkitkan; klien UDS (Unix) + helper `parse_duty_mode` |
| `ml/` | `battery/` terintegrasi dengan `rafiqalhaa/chronos2-battery-mesh` (Chronos-2 fine-tuned CPU `float32`, resampling 15 menit, kuantil p10/p50/p90 & ETA habis); server gRPC melayani `Health` & `ForecastBattery` (modul lain masih kerangka) |
| `gfc-ffi` | Binding UniFFI untuk protokol + trust store, `SignedAlert`, rantai perangkat, tanda tangan bundel 2 langkah (Kotlin terbangkitkan) |
| `gfc-magma` | Klien MAGMA + poller jadwal ADR-0004 (`MagmaHub`): cache single-flight yang bertahan lintas restart (`MAGMA_CACHE_DIR`), `Attributed<T>`, deteksi perubahan, sumber LIVE/SIMULASI; dipakai `apps/web` sebagai service (`GET /api/v1/gfc/live/status`) |
| `gfc-sim` | Kerangka yang terkompilasi + rencana per modul |
| `apps/web` | **Persistensi penuh PostgreSQL/PostGIS** (bukan in-memory): repository trips/observations/receipts/alerts/devices/transparency; handler memakai anchor kepercayaan **server** (root/region/receipt), waktu server, dan revokasi dari DB; endpoint admin ber-`Authorization`; 5 endpoint baru (`devices/activate`, `sync`, `live/status`, `audit/log`, `revocations/publish`). `MagmaHub` (gfc-magma) mulai saat boot hanya pada proses server HTTP (`serve`; perintah konsol seperti `migrate` tidak memulai poller kedua), LIVE hanya dengan `GFC_MAGMA_LIVE=true`; `/live/status` adalah satu-satunya endpoint status LIVE dan menyajikan data MAGMA apa adanya dengan atribusi, `503` "data MAGMA belum tersedia" bila kosong. Klien `gfc-rpc` terhubung lewat `MlGateway` pada `GET /api/v1/gfc/ml/health` dan `POST /api/v1/gfc/battery/forecast` (dengan fallback aturan linier deterministik bila layanan ML/UDS tidak tersedia). Penerbitan `SignedAlert` otomatis dari letusan baru belum disambungkan |
| `android/` | Belum dibuat (Hari 2) |

> Catatan verifikasi: test integrasi nyata ada di `apps/web/tests/api.rs` (butuh PostgreSQL/PostGIS
> lokal via `docker compose up -d db` dan `PGSSLMODE=disable`). Seluruh skenario DB dijalankan berurutan
> dalam satu `#[laravel::test]` agar berbagi satu pool koneksi.

### 6.1 Startup, `migrate`, dan nilai uji

`apps/web` me-resolve `TrustAnchors` saat boot. Di luar `APP_ENV=testing`, boot
gagal bila `GFC_ROOT_SEED`, `GFC_REGION_SEED`, `GFC_RECEIPT_SEED`,
`GFC_ADMIN_TOKEN`, atau `DATABASE_URL` kosong; nilai uji yang diketahui (seed
`1111…`/`2222…`/`3333…` dan token `test-admin-token`/`ci-test-admin-token`) juga
ditolak karena bila dipakai di deployment, akar kepercayaan/token admin menjadi
publik. Pesan error hanya menyebut nama variabel.

Karena perintah konsol juga mem-boot aplikasi, **`cargo run -- migrate` menuntut
trust anchor yang sama** (ketiga seed selalu wajib; token admin dan `DATABASE_URL`
wajib di luar testing). CI job test menyetel `APP_ENV=testing`, sehingga seed uji
repo sah dipakai untuk migrasi DB test. Lihat `apps/web/tests/startup.rs`.
