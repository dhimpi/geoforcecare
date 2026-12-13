# Laporan Proyek — GeoForceCare (GFC)

Dokumen ini disusun mengikuti **PK §6.3** (dokumentasi singkat aplikasi) dan menjadi rujukan tunggal
bagi juri. Detail teknis yang panjang ada di dokumen lain yang ditautkan di setiap bagian.

- **Nama aplikasi:** GeoForceCare (GFC)
- **Nama tim:** DOA IBU
- **Perguruan tinggi:** UIN Maulana Malik Ibrahim Malang
- **Anggota:**
  | Nama | Peran/fokus |
  |---|---|
  | DIMAS SETIA ADI | Backend, API, integrasi |
  | RAFIQ ALHARIRI ANDRIANSYAH | ML, data science, simulasi |
  | AHMAD RAMADHANI | Frontend web, aplikasi Android |
- **Repository:** <https://github.com/dhimpi/geoforcecare>
- **Branch penyerahan:** `master`
- **Video demo:** `demo-video/geoforcecare-demo-dubbing.mp4` (4:01, narasi Indonesia; lihat §12)
- **Versi dokumen:** 1.1 — 14 Desember 2026
- **Demo daring:** <https://app.geoforcecare.site> (konsol operator) dan
  <https://geoforcecare.site> (situs publik); jalur lokal: `http://localhost:8000`
- **Mode yang didemokan:** SIMULASI (`GFC_MAGMA_LIVE=false`); integrasi LIVE tersedia di kode
- **Status kepatuhan:** [`docs/COMPLIANCE.md`](COMPLIANCE.md)

### Peta dokumen ini terhadap PK §6.3

| Butir PK §6.3 | Bagian |
|---|---|
| Nama dan deskripsi aplikasi | §1 |
| Permasalahan yang ingin diselesaikan | §2 |
| Fitur utama dan cara kerja aplikasi | §4 dan §6.1 (alur per antarmuka) |
| Pemanfaatan API MAGMA | §5 |
| Teknologi yang digunakan | §6 |
| Petunjuk instalasi atau penggunaan | §7 (termasuk §7.1 demo 5 menit) |
| Tautan repository kode sumber | header dokumen dan `README.md` |

---

## 1. Deskripsi

GeoForceCare adalah **infrastruktur kehadiran** untuk gunung api: satu protokol beacon yang tahan
tanpa sinyal, satu akar kepercayaan, satu ledger yang bisa diaudit, dan satu mesin keterpaparan.
Semua tampilan (dashboard operator dan dua aplikasi Android) hanyalah klien dari ledger yang sama.

GFC **bukan** aplikasi prediksi gunung api dan **bukan** kanal peringatan resmi. Status dan
rekomendasi gunung api tetap milik PVMBG dan ditampilkan apa adanya.

## 2. Masalah yang diselesaikan

Erupsi Marapi 3 Desember 2023: status sudah Level II (Waspada) sejak 2011, radius 3 km, jalur
dibuka kembali Juli 2023, 75 pendaki berada di sekitar kawah, 23 meninggal. Data korban simpang
siur keesokan harinya.

Akar masalahnya bukan ketiadaan peringatan, melainkan:

1. peringatan resmi tidak berubah menjadi tindakan di lapangan;
2. tidak ada catatan pasti siapa yang berada di zona bahaya pada saat itu;
3. di jalur pendakian sering tidak ada sinyal, sehingga laporan tidak bisa dikirim.

## 3. Solusi dan posisi

Empat lapisan, dengan jaringan (mesh ponsel) sebagai alas dan klien di atasnya:

| Lapisan | Isi | Bukti |
|---|---|---|
| Protokol | beacon 13 byte: pseudonim berotasi 15 menit, payload terenkripsi, MAC 40 bit | `crates/gfc-protocol`, [`PROTOCOL.md`](PROTOCOL.md) |
| Akar kepercayaan | kunci akar Ed25519, sertifikat perangkat ECDSA P-256 di Keystore, pencabutan, log transparansi, peringatan bertanda tangan | `crates/gfc-trust` |
| Ledger kehadiran | ingest bundel, verifikasi, dedup, tanda terima Merkle | `crates/gfc-ledger` |
| Mesin keterpaparan | zona resmi, cek rute saat booking, headcount, daftar prioritas SAR | `crates/gfc-exposure`, `apps/web` |

Prinsip yang dipegang: **tanpa hardware tambahan** dan **tanpa ketergantungan layanan komersial**.
Satelit/LoRa/tag hanya bearer opsional di roadmap, bukan fitur jadi.

## 4. Fitur utama dan cara kerja

| Fitur | Cara kerja | Status/bukti |
|---|---|---|
| Beacon kehadiran | ponsel memancarkan 13 byte lewat BLE (Manufacturer Data 0xFFFF); ID berganti tiap 15 menit; relay/pendaki lain menyimpan paket tanpa perlu internet | diuji dua ponsel fisik (lihat §9) |
| Bundel DTN | paket disimpan lokal (TTL 48 jam), diunggah bertanda tangan saat ada jaringan, dihapus setelah tanda terima server | `POST /api/v1/gfc/bundles`, diuji |
| Aktivasi perangkat | QR dari operator → aplikasi membuat kunci ECDSA P-256 di Android Keystore → server menerbitkan sertifikat wilayah → aplikasi memverifikasi rantai | diuji Pendaki & KRB |
| Peringatan bertanda tangan | server menandatangani Ed25519; teks level/rekomendasi verbatim; aplikasi menolak tanda tangan tidak valid atau kedaluwarsa | diuji, teks identik di web & dua aplikasi |
| EWS ringkas | payload 77 byte dipecah 7 fragmen 11 byte untuk disiarkan BLE | diuji rakit ulang 77 byte |
| Dashboard operator | Live, Posko, Booking, Audit, Evaluasi, Simulasi; pemilih unit BPBD/Basecamp; panel operator ber-token | diuji 1366 px & 390 px |
| Posko | headcount zona + daftar prioritas SAR (P1/P2/P3) dari ledger | diuji; heuristik, bukan model |
| Booking | cek rute terhadap zona resmi dari teks rekomendasi MAGMA | API diuji; UI butuh data gunung |
| Audit | rantai hash, signed tree head, daftar pencabutan, penghitung penolakan | diuji ("RANTAI VALID") |
| Revokasi | daftar kumulatif bertanda tangan; perangkat berhenti memancar/relay | diuji (`revoked=true`) |
| Prakiraan baterai | Chronos-2 (`rafiqalhaa/chronos2-battery-mesh`) lewat gRPC | `SERVING`; galat prakiraan [BELUM DIUKUR] |
| Simulator | replay Marapi 75 pendaki sintetis + injeksi serangan | `crates/gfc-sim` |

## 5. Pemanfaatan API MAGMA

- **Hanya dari backend.** Satu-satunya jalur ke MAGMA adalah `crates/gfc-magma` yang dipakai
  `apps/web`. Secret Key dan token tidak pernah ada di frontend, aplikasi Android, log, atau repo;
  kredensial hanya di `.env` lokal (0600, di-ignore Git).
- **Autentikasi:** `POST /api/login/stakeholder` (App ID + Secret Key) → bearer token disimpan di
  server (`MAGMA_TOKEN_STATE_PATH`, 0600) dan dipakai ulang untuk setiap `/api/v2/**`.
- **Batas yang dipatuhi:** login **maksimal 1×/jam** (guard di kode + test), jeda antar-request
  ≥ 1 detik, anggaran harian di bawah kuota 5.000, cache wajib dengan TTL ≥ 3 detik (default 60 s),
  larangan polling < 3 detik, hanya endpoint yang ada di dokumentasi resmi (daftar putih 43 path).
- **Atribusi:** setiap nilai dibungkus `Attributed<T>` yang membawa sumber
  "MAGMA Indonesia, PVMBG", waktu terbit, waktu diambil, tanda basi, dan penyangkalan
  "Bukan kanal peringatan resmi PVMBG".
- **LIVE vs SIMULASI:** mode melekat pada sumber, bukan pada request; setiap tabel dan repository
  memfilter per `mode`; data SIMULASI tidak pernah berlabel MAGMA.
- **Endpoint yang dipakai** (ringkas): status/tingkat aktivitas gunung, rekomendasi (VAR),
  data geohazard, serta feed kejadian (VEN/VONA/CAP). Rincian + fakta dokumentasi:
  [`docs/adr/0003-api-magma.md`](adr/0003-api-magma.md), [`docs/adr/0004-pemakaian-magma.md`](adr/0004-pemakaian-magma.md).
- **Tidak ada pengujian keamanan terhadap MAGMA/PVMBG.** Fuzzing hanya untuk decoder milik sendiri.

Daftar putih berisi **43 endpoint GET** dari dokumentasi resmi (dikunci oleh test
`documentation_lists_43_get_endpoints`), mencakup grup:

| Kebutuhan GFC | Grup endpoint yang dipakai |
|---|---|
| Status & tingkat aktivitas | Status dan Informasi; Tingkat Aktivitas Gunung Api; Tingkat Aktivitas Gunung Api dan Tanggal Berlaku; Gunung Api / VAR; Gunung Api / VEN |
| Kejadian & laporan | Daftar/Cari Kejadian Letusan; Daftar/Cari Laporan; Laporan Aktivitas per Gunung Api; Rekomendasi Teknis |
| Peringatan dini | VONA (daftar, terkini, by volcano, by notice number); Common Alerting Protocol (CAP) |
| Bahaya lain (konteks) | Gempa Bumi; Gerakan Tanah; Geohazard Dashboard; Geohazard Location Awareness |
| Peta | Geospatial API (WMS layer, workspaces & layers) |

Endpoint di luar daftar itu ditolak **sebelum** request dikirim, sehingga GFC tidak pernah
“menebak” URL.

## 6. Arsitektur dan teknologi

```
Android (Kotlin/Compose)  ──BLE──►  Android lain (relay)  ──HTTPS──►  apps/web (Rust/Axum)
      │                                                                    │
      └────────────── QR aktivasi, /sync, /bundles ────────────────────────┤
                                                                           ├─ PostgreSQL/PostGIS
                                                                           ├─ gfc-ml (Python, gRPC via Unix socket)
                                                                           └─ gfc-magma → API MAGMA (LIVE saja)
```

Komponen inti di `crates/` (tanpa dependensi framework web): `gfc-protocol`, `gfc-trust`,
`gfc-ledger`, `gfc-exposure`, `gfc-magma`, `gfc-rpc`, `gfc-ffi`, `gfc-sim`.
UI: Inertia + React (dashboard), Kotlin + Jetpack Compose (Android), MapLibre + PMTiles self-host.
Data science: Python 3.12 + Chronos-2. Daftar versi & lisensi: [`THIRD_PARTY.md`](THIRD_PARTY.md).

### 6.1 Alur sistem per antarmuka

**Rantai data utama (semua antarmuka memakai ledger yang sama):**

```
Pendaki ──beacon 13 B──► Pendaki/relay lain ──bundel──► /api/v1/gfc/bundles ──► ledger (PostgreSQL)
   ▲                                                                              │
   └──────── /sync: SignedAlert + revokasi + zona ────── server ◄── proyeksi presence_current
                                                              │
                                      dashboard BPBD / Basecamp / publik (baca ledger + MAGMA)
```

#### A. Dashboard BPBD (komando & respons)

| Langkah | Yang dilakukan | Data yang bergerak |
|---|---|---|
| 1 | Buka `/live` | server membaca `MagmaHub` (cache, atribusi, tanda basi) → halaman |
| 2 | Buka `/posko` | `presence_current` + alert aktif → headcount + daftar prioritas SAR |
| 3 | Buka Panel Operator → isi token | aksi tulis: registrasi trip, terbit alert, revokasi (`Bearer`) |
| 4 | Buka `/audit` | rantai hash, daftar pencabutan, penghitung penolakan |
| 5 | Buka `/evaluasi`, `/simulasi` | metrik terukur / skenario sintetis |

Navigasi unit BPBD: **Live, Posko, Audit, Evaluasi, Simulasi**. Tidak ada akses tulis tanpa token;
halaman hanya membaca proyeksi server, tidak pernah menyentuh basis data langsung.

#### B. Dashboard Basecamp Pendakian

| Langkah | Yang dilakukan | Data yang bergerak |
|---|---|---|
| 1 | Pindah unit ke **Basecamp** (nav: Live, Posko, Booking, Simulasi) | pilihan unit hanya mengubah tampilan, bukan hak akses |
| 2 | Panel Operator → **Perangkat & QR → Aplikasi Pendaki** | `POST /trips/register` (Bearer) → `trip_id`, `booking_token`, `device_key` + QR |
| 3 | Tunjukkan QR ke pendaki; pendaki mengetik token booking & kunci perangkat | `POST /devices/activate` (token booking) → sertifikat perangkat |
| 4 | Pantau `/posko` dan `/live` selama pendakian | proyeksi ledger + status MAGMA |
| 5 | `/booking`: isi waypoint rute sebelum naik | `POST /booking/check` → rute vs zona resmi |

#### C. Dashboard publik (tanpa login)

| Langkah | Yang dilakukan | Data yang bergerak |
|---|---|---|
| 1 | `/` | kartu unduh APK v0.3.1 + penyangkalan PVMBG |
| 2 | `/live` | status MAGMA apa adanya (sumber, waktu terbit, waktu diambil, tanda basi) |
| 3 | `/booking` | cek keterpaparan rute (rate limit per IP); butuh data gunung dari MAGMA |
| 4 | — | **tidak ada aksi tulis** dan tidak ada kredensial di sisi klien |

#### D. Aplikasi mobile Masyarakat KRB

| Langkah | Yang dilakukan | Data yang bergerak |
|---|---|---|
| 1 | Aktivasi: petugas mengisi token operator | `POST /devices/activate` (`kind=krb_resident`) → sertifikat; kunci ECDSA di Keystore |
| 2 | Beranda → **Sinkronkan** | `GET /sync`: `SignedAlert`, daftar pencabutan, zona, versi graf |
| 3 | Peringatan (tanpa konfirmasi baca, sesuai peran) | teks level/rekomendasi verbatim + pita SIMULASI |
| 4 | **Nyalakan relay** | memancarkan fragmen EWS 12 byte agar pendaki di sekitar dapat merakit 77 byte |
| 5 | Antrean unggahan | menyimpan rekaman 27 byte yang diterima lewat GATT; unggah saat ada internet |
| 6 | Bila dicabut | banner “Perangkat ini dicabut”; relay dan pemancar dimatikan |

Catatan jujur: sisi penerima GATT sudah ada, tetapi **klien GATT belum diimplementasikan**, sehingga
pertukaran bundel 27 byte antar-ponsel belum berjalan; yang berfungsi adalah penerimaan peringatan
dan siaran fragmen EWS.

#### E. Aplikasi mobile Pendaki

| Langkah | Yang dilakukan | Data yang bergerak |
|---|---|---|
| 1 | Aktivasi: pindai QR atau isi manual (`trip_id`, booking token, kunci perangkat) | `POST /devices/activate` → sertifikat → verifikasi rantai |
| 2 | Beranda → **Nyalakan** | beacon 13 byte tiap siklus; tiga angka (beacon terkirim, ponsel terdeteksi, menunggu unggah) |
| 3 | Mendengar beacon pendaki lain | bundel 13 byte disimpan lokal (TTL 48 jam) |
| 4 | **Kirim SOS** | bit SOS ikut di setiap beacon sampai dibatalkan |
| 5 | **Sinkronkan** | `GET /sync` → alert + revokasi + zona; kunci tanda terima |
| 6 | **Unggah** | `POST /bundles` bertanda tangan → tanda terima Merkle → bundel dihapus |
| 7 | Peringatan → “Saya sudah membaca…” | status konfirmasi dikirim lewat beacon berikutnya (`alert_ack`) |
| 8 | Bila dicabut | pemancar berhenti; data tersimpan tetap ada |

**Titik serah data:** operator → QR → ponsel; ponsel → BLE → ponsel lain; ponsel → HTTPS → ledger;
ledger → proyeksi → dashboard; server → `/sync` → ponsel. Setiap titik punya kegagalan yang
ditangani: tanpa internet bundel disimpan, tanpa data MAGMA halaman menyatakan “belum tersedia”,
dan perangkat tercabut berhenti memancar.

## 7. Petunjuk instalasi

**Server (Docker, cara terpendek):**

```bash
cp deploy/.env.example deploy/.env      # isi nilai acak seperti petunjuk di file
docker compose -f deploy/compose.yml --env-file deploy/.env up -d --build
docker compose -f deploy/compose.yml --env-file deploy/.env ps    # db/ml/web healthy
bash deploy/smoke.sh http://localhost:8000
```

Web hanya terbuka di `127.0.0.1:${GFC_WEB_PORT}`; untuk demo daring gunakan profil Caddy
(`--profile https`) atau tunnel yang disetujui panitia. Detail: [`deploy/README.md`](../deploy/README.md).

**Pengembangan lokal:** `cp .env.example .env`, lalu `just setup`, `just check`, `just test`
(butuh Rust ≥ 1.99, `just`, `uv`, Docker, Node.js).

**Android:** `just android-lib` lalu `cd android && ./gradlew :app:assembleHikerDebug :app:assembleKrbDebug`
(butuh JDK 17, SDK 34, NDK 27, `cargo-ndk`, target Rust Android). APK rilis v0.3.1 tersedia di
GitHub Releases.

### 7.1 Menjalankan demo (5 menit)

```bash
# 1. server
cp deploy/.env.example deploy/.env        # isi APP_KEY, POSTGRES_PASSWORD, GFC_ADMIN_TOKEN, tiga seed
docker compose -f deploy/compose.yml --env-file deploy/.env up -d --build
docker compose -f deploy/compose.yml --env-file deploy/.env ps        # db/ml/web healthy
bash deploy/smoke.sh http://localhost:8000                            # harapan: lulus 17, gagal 0

# 2. dashboard
# buka http://localhost:8000  → Panel Operator → isi GFC_ADMIN_TOKEN (lihat §8.1)
#   → Perangkat & QR → Daftarkan perjalanan (catat trip_id, booking_token, device_key)
#   → Peringatan EWS → Terbitkan peringatan (SIMULASI)

# 3. aplikasi Android (per ponsel)
adb install -r geoforcecare-hiker-0.3.1-debug.apk
adb reverse tcp:8000 tcp:8000              # alamat server di aplikasi: http://localhost:8000
# buka aplikasi → Isi manual / Pindai QR → Aktifkan
# Beranda → Nyalakan (pemancar) → Sinkronkan → Peringatan → "Saya sudah membaca..."
# Pengaturan → Antrean unggahan → Unggah (butuh Sinkronkan lebih dulu)
```

Untuk uji BLE, gunakan **dua ponsel** dengan dua trip berbeda: keduanya “Nyalakan”, dekatkan,
lalu lihat angka “Ponsel terdeteksi” naik dan “Menunggu unggah” bertambah sebelum diunggah.

## 8. Akses demo

Demo daring: konsol operator <https://app.geoforcecare.site> dan situs publik
<https://geoforcecare.site> (HTTPS). Jalur lokal: `http://localhost:8000`.

Tidak ada akun per peran. Operator memakai `GFC_ADMIN_TOKEN` (header `Authorization: Bearer`),
pendaki memakai `booking_token` yang diterbitkan saat trip diregistrasi, warga KRB diaktivasi
operator dengan token yang sama. Demo memakai `GFC_OPERATING_MODE=SIMULASI`.

### 8.1 Cara mendapatkan token operator (`GFC_ADMIN_TOKEN`)

`GFC_ADMIN_TOKEN` adalah **secret deployment yang ditetapkan tim saat deploy**. Token ini bukan
akun dan bukan token MAGMA: aplikasi tidak menerbitkannya lewat login, dan tidak ada endpoint
"minta token". Server hanya membandingkan nilai yang tersimpan di environment dengan header
`Authorization: Bearer <token>` pada setiap aksi tulis operator.

**Untuk juri pada demo daring:**

1. Buka <https://app.geoforcecare.site>. Halaman publik — Live, Booking, dan Audit — dapat dibaca
   tanpa token.
2. Token demo untuk aksi operator diserahkan oleh tim melalui kanal penyerahan/presentasi lomba.
   Token sengaja tidak ditempel di repo, video, README, atau QR (aturan §2.3 dan ADR-0009).
3. Di halaman tersebut, buka **Panel Operator** → kolom **Bearer token** → tempel token → **Simpan**.
   Token hanya disimpan di `sessionStorage` tab itu, hilang saat tab ditutup, dan tidak pernah
   masuk ke QR.
4. Setelah tersimpan, aksi bertanda Bearer aktif: daftar trip, registrasi perjalanan,
   penerbitan peringatan, dan revokasi. Tanpa token, aksi tersebut ditolak (401/403).

**Untuk operator yang menjalankan server sendiri**, nilai token dibaca dari environment:

```bash
# stack Docker (deploy/.env)
grep '^GFC_ADMIN_TOKEN=' deploy/.env

# server lokal dirintis dari apps/web
grep '^GFC_ADMIN_TOKEN=' apps/web/.env
```

Untuk membuat atau mengganti token: `openssl rand -hex 24`, ganti nilainya di berkas `.env`
yang sama, lalu restart layanan (`docker compose -f deploy/compose.yml --env-file deploy/.env up -d`
atau server lokalnya). Jangan menjalankan ulang `cp deploy/.env.example deploy/.env` pada
deployment yang sudah berjalan karena akan menimpa nilai lama.

**Juri yang menjalankan demo dari repo secara lokal tidak perlu meminta token dari tim.** Saat
menyalin `deploy/.env.example` menjadi `deploy/.env` (atau `apps/web/.env.example` menjadi
`apps/web/.env`), isi `GFC_ADMIN_TOKEN` dengan nilai acak buatan sendiri — misalnya hasil
`openssl rand -hex 24` — lalu pakai nilai yang sama di Panel Operator. Setiap deployment lokal
punya tokennya sendiri; tidak ada token pusat yang harus dibagikan.

**Bila token kosong atau salah:** di luar `APP_ENV=testing`, server menolak start bila
`GFC_ADMIN_TOKEN` kosong; nilai uji bawaan repo (`test-admin-token`, `ci-test-admin-token`)
juga ditolak. Saat runtime, token kosong menghasilkan HTTP 503, header tanpa skema `Bearer`
menghasilkan HTTP 401, dan token salah menghasilkan HTTP 403.

## 9. Hasil pengujian terukur

Diukur 13 Desember 2026. Lingkungan: Windows 11, Docker Engine 29.10.1 (Desktop 4.102.0),
Compose v5.8.1; emulator API 34; dua ponsel fisik (Huawei ELS-NX9 API 29, topaz API 35).

| Pengujian | Hasil |
|---|---|
| Build stack Docker | 653 detik (dengan cache); image `gfc-web` 205 MB, `gfc-ml` 2,85 GB, `postgis` 1,01 GB |
| Kesehatan stack | `db`/`ml`/`web` healthy, `migrate` exit 0 |
| `deploy/smoke.sh` | **17 lulus, 0 gagal**; dengan `--write`: **20 lulus, 0 gagal** |
| `/api/v1/gfc/ml/health` | `SERVING`, model `rafiqalhaa/chronos2-battery-mesh` |
| Web 7 halaman @1366 px & 390 px | semua 200, tanpa overflow horizontal, tanpa error console (kecuali 404 `/tiles/osm.pmtiles` yang dijelaskan di layar) |
| Unit test Android | 17 lulus per varian, 0 gagal |
| APK rilis v0.3.1 | SHA-256 cocok dengan `SHA256SUMS.txt` |
| Aktivasi | Pendaki dan KRB berhasil; uji negatif token salah → `HTTP 403` dengan alasan server |
| BLE dua ponsel fisik | Ponsel terdeteksi **18** (HP A) dan **48** (HP B) |
| Unggahan bundel | antrean **4 → 0** dan **3 → 0**; observasi server **7 → 10** |
| Anti-replay | 1 observasi duplikat ditolak (`rejected_observations.reason = replay`) |
| Revokasi | KRB menampilkan "Perangkat ini dicabut" (`revoked=true`, relay mati) |

Yang **belum** terukur ditulis apa adanya: galat prakiraan baterai (MAE/CRPS), konsumsi daya per
mode duty-cycle, dan relay BLE antar banyak ponsel.

## 10. Batasan yang diketahui

- iOS di luar cakupan (tidak mengizinkan Manufacturer Data saat advertising).
- Satelit/LoRa/tag hanya roadmap, bukan fitur jadi.
- Pertukaran bundel 27 byte lewat GATT baru tersedia sisi server (belum ada klien GATT).
- `DetectResponses` (model respons penuh) belum aktif; daftar SAR memakai heuristik ledger.
- Headcount zona hanya terisi bila GPS perangkat berada di dalam zona resmi.
- Data replay Marapi sepenuhnya sintetis; tidak memakai data pribadi korban.

## 11. Komponen dan lisensi

Ringkasan komponen utama (nama, versi, sumber, lisensi). Daftar **lengkap** termasuk dependensi
transitif, data, model, dan alat bantu ada di [`THIRD_PARTY.md`](THIRD_PARTY.md); hasil pemindaian
dependensi di [`docs/audits/`](audits/).

| Komponen | Versi | Sumber | Lisensi | Peran |
|---|---|---|---|---|
| laravel-rust | 0.3.0 | crates.io | MIT | kerangka web (Axum/Tokio, Inertia) |
| react / react-dom | 19.3.0 | npm | MIT | UI dashboard |
| maplibre-gl | 6.22.0 | npm | BSD-3-Clause | peta (tiles PMTiles self-host) |
| @fontsource/{inter, space-grotesk, jetbrains-mono} | 5.3.x | npm | SIL OFL 1.1 | font dibundel, tanpa CDN |
| aes / cmac / hkdf / sha2 | 0.9.4 / 0.8.0 / 0.13.0 / 0.11.3 | crates.io | MIT OR Apache-2.0 | kriptografi protokol beacon |
| subtle | 2.6.1 | crates.io | BSD-3-Clause | perbandingan MAC constant-time |
| zeroize | 1.9.2 | crates.io | Apache-2.0 OR MIT | pembersihan material kunci |
| aws-lc-rs | 1.19.0 | crates.io | ISC AND (Apache-2.0 OR ISC) | Ed25519 & ECDSA P-256 |
| reqwest | 0.13.5 | crates.io | MIT OR Apache-2.0 | HTTPS ke API MAGMA (backend) |
| Kotlin + AndroidX (Core, Activity, Lifecycle, Room, WorkManager) | 2.0.21 / 1.13.1–2.9.1 | Google Maven | Apache-2.0 | aplikasi Android (Pendaki & KRB) |
| chronos-forecasting | 3.0.0 | PyPI | Apache-2.0 | prakiraan baterai (Chronos-2) |
| torch (CPU) | 2.15.0+cpu | indeks PyTorch | Apache-2.0 + BSD/ISC/MIT (lihat daftar) | runtime ML |
| scikit-learn / networkx | 1.9.1 / 3.7 | PyPI | BSD-3-Clause | analitik & graf kontak |
| lifelines / ruptures | 0.30.3 / 1.1.10 | PyPI | MIT / BSD | survival analysis & changepoint |
| Chronos-2 + fine-tune `rafiqalhaa/chronos2-battery-mesh` | 119,5 juta parameter | Hugging Face | Apache-2.0 | model prakiraan baterai |
| `postgis/postgis` | 18-3.7 | Docker Hub | PostgreSQL License + GPL-2.0-or-later (layanan terpisah) | basis data |
| `caddy` | 2 | Docker Hub | Apache-2.0 | reverse proxy HTTPS (opsional) |
| `python` (runtime ML) | 3.12-slim-bookworm | Docker Hub | PSF-2.0 + paket Debian | runtime layanan ML |

Semua komponen runtime bersifat open source dengan lisensi yang dapat diidentifikasi; tidak ada
layanan peta/notifikasi proprietary di jalur aplikasi (peta memakai MapLibre + PMTiles self-host,
notifikasi memakai sistem operasi). Alat bantu pengembangan (editor, kompiler, asisten AI) tidak
termasuk komponen runtime.

## 12. Video demo

Video demo tersedia di repositori, durasi **4:01** (1920×1080), narasi Bahasa Indonesia:

| Berkas | Isi |
|---|---|
| `demo-video/geoforcecare-demo-dubbing.mp4` | versi final bernarasi (28,7 MB) |
| `demo-video/geoforcecare-demo-tanpa-suara.mp4` | versi tanpa audio untuk penyuntingan (25,1 MB) |
| `demo-video/geoforcecare-demo-narasi-id.mp3` | audio narasi (5,5 MB) |
| `demo-video/naskah-narasi-dubbing.md` | naskah 16 segmen |

Yang ditampilkan: masalah Marapi 2023; status MAGMA apa adanya (69 gunung api, sumber dan waktunya);
cek rute booking terhadap zona 3 km; headcount Posko — angka Live nol dinyatakan jujur; mode
SIMULASI ber-watermark dengan enam uji T1–T6; replay 75 pendaki dengan 301 beacon — tiga serangan
(beacon palsu, replay, relay jauh) ditolak dan 298 rekaman diterima, 75 orang terhitung di zona;
audit rantai hash; uji dua ponsel dalam mode pesawat (BLE, unggah saat online tiba, tanda terima
Merkle); prakiraan baterai Chronos-2 (82% → 75% mode Cadangan, 61% mode Burst); serta penutup yang
menyatakan batasan dan bahwa status tetap milik MAGMA Indonesia, PVMBG.

## 13. Asisten AI dan HKI

- Asisten AI yang dipakai beserta bagiannya: [`AI_ASSISTANTS.md`](AI_ASSISTANTS.md).
  GFC tidak memakai LLM di runtime maupun di jalur kritis.
- Hak ekonomi atas karya diserahkan kepada PVMBG sesuai PK §9 melalui surat pernyataan tim;
  lisensi repository menunggu klarifikasi dan dicatat di `docs/adr/`.
