# GeoForceCare (GFC)

Infrastruktur kehadiran terpercaya untuk peringatan dini berbasis keterpaparan (*exposure-based early
warning*): memetakan siapa berada di zona bahaya gunung api, bahkan saat sinyal seluler hilang.

> **Penyangkalan Resmi:** Aplikasi ini bukan merupakan kanal peringatan resmi PVMBG
> (**Bukan kanal peringatan resmi PVMBG**). Status dan rekomendasi tingkat aktivitas gunung api
> ditampilkan apa adanya dari **MAGMA Indonesia, PVMBG** beserta waktu pembaruan datanya.
> GFC tidak memprakirakan, menafsirkan ulang, atau mengubah status gunung api, dan tidak
> mengeluarkan perintah evakuasi (wewenang BPBD/pemda).

Peserta **MAGMA API Hack 2026** (PVMBG / Badan Geologi). Status repo: **integrasi (13 Des 2026)** -
lihat [Status](#status).

- **Repository:** <https://github.com/dhimpi/geoforcecare>
- **Laporan proyek (PK §6.3):** [`docs/LAPORAN.md`](docs/LAPORAN.md) — versi Word: `docs/LAPORAN.docx`
- **Kepatuhan terhadap peraturan lomba:** [`docs/COMPLIANCE.md`](docs/COMPLIANCE.md)

## Masalah

Korban di gunung api jatuh bukan karena peringatan tidak ada, tetapi karena peringatan resmi tidak
berubah menjadi tindakan, dan tidak ada catatan pasti siapa yang berada di zona bahaya. Kasus acuan:
erupsi Marapi 3 Desember 2023 — status Level II sejak 2011 dengan rekomendasi radius 3 km, jalur
dibuka kembali Juli 2023, 75 pendaki di sekitar kawah, 23 meninggal, dan data korban simpang siur
keesokan harinya.

## Solusi

"Menjadi sistem, bukan sistem untuk sistem." GFC adalah infrastruktur dengan empat lapisan —
**Protokol**, **Akar kepercayaan**, **Ledger kehadiran**, **Mesin keterpaparan** — di atas jaringan
mesh ponsel (BLE, *delay-tolerant networking*) tanpa hardware tambahan. Semua UI (pendaki, posko
SAR/BPBD, booking) hanyalah klien dari ledger yang sama.

Peran dalam kerangka Early Warnings for All (4 pilar):

| Pilar | Peran |
|---|---|
| 1. Pengetahuan risiko | GFC: cek rute vs zona resmi saat booking; peta keterpaparan dinamis |
| 2. Pemantauan & prakiraan | **PVMBG**: status & rekomendasi MAGMA dipakai apa adanya |
| 3. Diseminasi | GFC: peringatan bertanda tangan menyebar lewat mesh ke jalur tanpa sinyal |
| 4. Kesiapan respons | GFC: headcount seketika, siapa bergerak/diam → prioritas SAR |

## Fitur

| Fitur | Status |
|---|---|
| Protokol beacon 13 byte: pseudonim berotasi 15 menit, payload terenkripsi, MAC 40 bit | ✅ `crates/gfc-protocol` |
| Rekaman observasi relay 27 byte + ID deterministik (unggahan idempoten) | ✅ `crates/gfc-protocol` |
| Binding Android (UniFFI → Kotlin) untuk protokol | ✅ `crates/gfc-ffi` |
| Kontrak gRPC inti ↔ layanan ML + klien/servernya | ✅ kerangka (`proto/`, `gfc-rpc`, `ml/`) |
| Adapter MAGMA: guard login 1×/jam, token 0600 dipakai ulang, daftar putih 43 endpoint resmi, jeda ≥ 1 s; poller jadwal ADR-0004, cache single-flight, `Attributed<T>`, deteksi perubahan status/letusan/laporan khusus | ✅ `crates/gfc-magma`, dipakai `apps/web` (`GET /api/v1/gfc/live/status`) |
| Akar kepercayaan Ed25519, sertifikat perangkat, pencabutan, log transparansi, `SignedAlert` | ✅ `crates/gfc-trust`, dipakai `apps/web` |
| Ledger: ingest bundel, verifikasi, dedup, tanda terima Merkle | ✅ `crates/gfc-ledger` + endpoint ingest `apps/web`; cek relay-jauh dan replay lintas bundel belum aktif ([ADR-0006](docs/adr/0006-batas-keamanan-sprint.md)) |
| Cek keterpaparan rute saat booking, headcount per zona | ✅ `crates/gfc-exposure` + `POST /api/v1/gfc/booking/check` dan `/headcount`; teks rekomendasi tanpa pola jelas ditandai "perlu verifikasi manual" |
| Mesh Android: advertise/scan BLE, GATT, DTN spray-and-wait | ⏳ sebagian: beacon BLE, penyimpanan bundel DTN, aktivasi, sync, dan unggah diuji di emulator; BLE/GATT antar-ponsel fisik belum diuji |
| Halaman Live / Posko / Booking / Audit / Evaluasi / Simulasi | ✅ `apps/web/resources/js/pages/` |
| Simulator & replay sintetis Marapi 75 pendaki | ✅ sebagian `crates/gfc-sim`: 75 pendaki, zona sintetis 3 km dari titik MAGMA, headcount per orang, injeksi beacon palsu dan replay; peringatan dan respons belum disimulasikan ([hasil](scenarios/marapi-2023/README.md)) |
| Prakiraan baterai Chronos-2 (fine-tune `rafiqalhaa/chronos2-battery-mesh`) lewat gRPC | ✅ `ml/src/gfc_ml/battery/` + `POST /api/v1/gfc/battery/forecast`; galat prakiraan [BELUM DIUKUR] |

## Cara memakai API MAGMA

- **Dokumentasi resmi:** <https://documenter.getpostman.com/view/8106830/2sBY4Mu1rW>; fakta dan
  keputusan di [`docs/adr/0003-api-magma.md`](docs/adr/0003-api-magma.md). Base URL
  `https://vsi.esdm.go.id/data` (`MAGMA_BASE_URL`) diambil dari contoh URL di dokumentasi itu. GFC hanya
  memanggil endpoint yang tercantum di sana dan **tidak menebak** URL/endpoint.
- **Hanya backend** (`crates/gfc-magma`) yang memanggil MAGMA. Secret Key/token tidak pernah ada di
  frontend, aplikasi Android, log, atau repo; kredensial tim hanya ada di `.env` lokal.
- **Kredensial bersama tim:** satu pasang untuk seluruh tim, dan batas login serta kuota berlaku per
  kredensial, bukan per orang. Satu pemegang login; anggota lain tidak login sendiri. Aturan lengkapnya:
  [`docs/SECURITY.md`](docs/SECURITY.md) §5.1.
- **Autentikasi:** `POST /api/login/stakeholder` dengan App ID + Secret Key menghasilkan *bearer token*
  untuk header `Authorization` di setiap `/api/v2/**`. Token berlaku sampai kredensial berakhir
  (14 Des 2026 07.00 WIB), jadi login cukup sekali: token disimpan di server
  (`MAGMA_TOKEN_STATE_PATH`, 0600) dan dipakai ulang. Guard **login maksimal 1×/jam** ditegakkan di kode
  dan diuji. URL login memuat Secret Key, sehingga tidak pernah ditulis ke log.
- **Kuota** per App ID: 60 permintaan/menit dan 5.000 permintaan/hari untuk `/api/v2`; respons 429
  dihormati lewat `Retry-After`.
- **Cache wajib**, TTL ≥ 3 s (bawaan 60 s, `MAGMA_CACHE_TTL_SECS`), satu fetch bersama untuk semua
  request. Data lebih tua dari `MAGMA_STALE_AFTER_SECS` ditandai **"mungkin tidak terkini"**.
- **Jadwal polling** ([ADR-0004](docs/adr/0004-pemakaian-magma.md)): `status-date` dan feed CAP tiap
  60 s, laporan khusus tiap 10 menit, VAR tiap 15 menit, daftar gunung api tiap 6 jam (1.684 permintaan
  `/api/v2`/hari menurut jadwal). Detail letusan (CAP VEN + VEN) diambil sekali per entri feed baru.
  Uji cepat terhadap API sungguhan, memakai token tersimpan tanpa login:
  `cargo run -q -p gfc-magma --example poll -- 70`.
- **Cache disk** (`MAGMA_CACHE_DIR`, di luar repo): jawaban terakhir dimuat lagi saat restart, dan jawaban
  yang masih lebih muda dari intervalnya tidak diminta ulang. Setelah kredensial berakhir, data terakhir
  tetap tampil berlabel "mungkin tidak terkini".
- **Atribusi:** setiap tampilan memuat sumber "MAGMA Indonesia, PVMBG", waktu terbit, waktu diambil,
  dan penyangkalan "Bukan kanal peringatan resmi PVMBG". Teks status/rekomendasi disalin byte-for-byte.
- Tidak ada fuzzing, scanning, load test, atau uji penetrasi terhadap API MAGMA/sistem PVMBG.

## Arsitektur singkat

```
Klien   : Android pendaki · Posko SAR/BPBD · Booking (mock AKTN) · Audit   ← apps/web (Laravel Rust)
Inti    : gfc-protocol · gfc-trust · gfc-ledger · gfc-exposure · gfc-magma · gfc-rpc ⇄ ml/ (Python)
Jaringan: mesh BLE ponsel (DTN) · pendaki turun = data mule · ponsel petugas pos = gateway
```

Rincian: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) · protokol: [`docs/PROTOCOL.md`](docs/PROTOCOL.md) ·
keamanan: [`docs/SECURITY.md`](docs/SECURITY.md) · kepatuhan lomba: [`docs/COMPLIANCE.md`](docs/COMPLIANCE.md).

## Teknologi

Rust 2024 (≥ 1.99) · RustCrypto (AES, CMAC, HKDF, SHA-2) · tonic/prost (gRPC) · UniFFI (Kotlin) ·
Laravel Rust beta (Axum + Inertia React, diputuskan setelah spike) · PostgreSQL + PostGIS ·
Python 3.12 + uv (PyTorch CPU, Chronos-2, NetworkX, ruptures, lifelines, scikit-learn) ·
Kotlin + Jetpack Compose · MapLibre GL JS + deck.gl dengan tile PMTiles self-host (OSM).
Daftar komponen + lisensi: [`docs/THIRD_PARTY.md`](docs/THIRD_PARTY.md).

## Instalasi

Prasyarat: Rust ≥ 1.99 (rustup), [`just`](https://github.com/casey/just), [`uv`](https://docs.astral.sh/uv/),
Docker, Node.js (untuk `apps/web`), [`gitleaks`](https://github.com/gitleaks/gitleaks) ≥ 8.25.
Opsional: `cargo-audit`, `cargo-deny`, `cargo-ndk` + Android NDK, toolchain nightly + `cargo-fuzz`.

```bash
cp .env.example .env     # isi nilai lokal; .env tidak pernah di-commit
just setup               # cek Rust, uv sync, stub gRPC, docker compose up -d db
just check               # fmt, clippy, ruff, gitleaks
just test                # Rust, ML, cek silang test vector
just demo                # belum tersedia; lihat bagian Status
```

Windows: jalankan `just` dari Git Bash atau WSL2; stack penuh (Unix socket ML, fuzzing) di
Linux/WSL2 — lihat [`docs/adr/0002-lingkungan-pengembangan.md`](docs/adr/0002-lingkungan-pengembangan.md).
Bila port 5432 sudah dipakai proyek lain: `GFC_DB_PORT=5442 docker compose up -d db` dan sesuaikan
port di `DATABASE_URL`.

## Akun demo per peran

Tidak ada akun per peran. Operator memakai `GFC_ADMIN_TOKEN` pada header `Authorization`;
pendaki memakai `booking_token` yang diterbitkan saat trip diregistrasi. Demo lokal memakai
mode `SIMULASI` (`GFC_MAGMA_LIVE=false`).

### Cara mendapatkan token operator (`GFC_ADMIN_TOKEN`)

Token operator adalah **secret deployment yang ditetapkan saat deploy**, bukan akun yang
diterbitkan aplikasi dan bukan token MAGMA. Tidak ada login atau endpoint untuk memintanya;
server membandingkannya dengan header `Authorization: Bearer <token>`.

- **Di demo daring** (<https://app.geoforcecare.site>): Live, Booking, dan Audit terbuka tanpa
  token. Token untuk aksi operator diserahkan tim melalui kanal penyerahan/presentasi, lalu
  diketik di **Panel Operator → Bearer token → Simpan** (hanya disimpan di `sessionStorage`).
- **Di server yang kamu jalankan sendiri:** nilainya ada di environment —
  `grep '^GFC_ADMIN_TOKEN=' deploy/.env` (Docker) atau `grep '^GFC_ADMIN_TOKEN=' apps/web/.env`
  (lokal). Untuk mengganti: `openssl rand -hex 24`, ubah nilai itu, lalu restart layanan.
- **Menjalankan demo lokal dari repo:** tidak perlu token dari tim — isi sendiri
  `GFC_ADMIN_TOKEN` (mis. `openssl rand -hex 24`) di `apps/web/.env`/`deploy/.env`, lalu pakai
  nilai yang sama di Panel Operator.
- Di luar `APP_ENV=testing` token kosong membuat server menolak start; nilai uji
  `test-admin-token`/`ci-test-admin-token` juga ditolak. Detail lengkap ada di
  [`docs/LAPORAN.md`](docs/LAPORAN.md) §8.1.

## Video demo

Durasi **4:01**, 1920×1080, narasi Bahasa Indonesia. Berkas di folder [`demo-video/`](demo-video/):

| Berkas | Isi |
|---|---|
| `geoforcecare-demo-dubbing.mp4` | versi final bernarasi (28,7 MB) |
| `geoforcecare-demo-tanpa-suara.mp4` | versi tanpa audio untuk penyuntingan (25,1 MB) |
| `geoforcecare-demo-narasi-id.mp3` | audio narasi (5,5 MB) |
| `naskah-narasi-dubbing.md` / `naskah-narasi.md` | naskah 16 segmen |

Isi video: masalah Marapi 2023, status MAGMA apa adanya, cek rute saat booking, mode SIMULASI
T1–T6, replay 75 pendaki (301 beacon; 3 serangan ditolak, 298 diterima), audit rantai hash, uji
dua ponsel dalam mode pesawat (BLE → unggah saat online → tanda terima Merkle), prakiraan baterai
Chronos-2, dan pernyataan batasan.

Skenario uji untuk juri (T1–T6) ada di CLAUDE.md §10.4.

## Batasan yang diketahui

- **iOS di luar scope** lomba: iOS tidak mengizinkan Manufacturer Data saat advertising. Android saja.
- **Satelit/LoRa/tag** hanya bearer opsional di roadmap, **bukan** fitur jadi dan tidak didemokan.
- **Data replay sintetis**: skenario Marapi memakai 75 pendaki sintetis dan zona sintetis; tidak memakai
  data pribadi korban nyata.
- Semua angka kinerja berasal dari pengukuran yang bisa diulang; yang belum diukur ditulis
  "[BELUM DIUKUR]" (lihat [`docs/BENCHMARKS.md`](docs/BENCHMARKS.md)).

## Status

Per 13 Des 2026. Bagian "sudah berjalan" hanya memuat hal yang benar-benar ada di repo dan sudah
dijalankan secara lokal; yang belum diuji atau belum diukur ditandai eksplisit.

**Sudah berjalan**

- `crates/`: `gfc-protocol` (codec 13 byte, vektor uji, proptest, fuzz, benchmark), `gfc-trust`
  (Ed25519/P-256, sertifikat perangkat, pencabutan, log transparansi, `SignedAlert`), `gfc-ledger`
  (ingest 27 byte, dedup, tanda terima Merkle), `gfc-exposure` (zona resmi, headcount), `gfc-ffi`
  (binding UniFFI), dan `gfc-sim` (replay sintetis + injeksi serangan).
- `gfc-magma`: klien, poller, dan cache disk dengan guard login 1/jam serta atribusi. Demo lokal
  memakai fixture SIMULASI (`GFC_MAGMA_LIVE=false`), bukan panggilan MAGMA langsung.
- `apps/web` (Laravel Rust): registrasi trip, aktivasi perangkat, ingest bundel bertanda tangan,
  `/sync` + verifikasi peringatan, penerbitan peringatan + log transparansi, halaman
  Live/Posko/Booking/Audit/Evaluasi/Simulasi.
- `android/`: beacon BLE, penyimpanan bundel DTN, aktivasi dengan Keystore, sinkronisasi dan
  verifikasi `SignedAlert`, unggah bundel bertanda tangan. Diuji ujung-ke-ujung di emulator
  terhadap backend lokal: aktivasi, sync, peringatan SIMULASI terverifikasi, serta unggah
  1 observasi dengan tanda terima.
- `apps/site`: situs publik terpisah dari konsol operator.

**Belum selesai / belum diukur**

- BLE/GATT antar-perangkat fisik belum diuji; konsumsi daya per mode masih **[BELUM DIUKUR]**.
- Modul `ml/`: prakiraan baterai Chronos-2 melayani `ForecastBattery` (dipakai
  `/api/v1/gfc/battery/forecast`); posisi, perjumpaan, respons, dan anomali masih kerangka (RPC
  `UNIMPLEMENTED`). Galat prakiraan baterai masih **[BELUM DIUKUR]**.
- `just demo` belum tersedia; demo lokal masih dijalankan manual (backend + situs + emulator).
- iOS, satelit/LoRa, dan TabPFN/Prithvi tetap di luar scope sprint ini.

## Lisensi & HKI

Belum ditetapkan. Hak ekonomi atas karya yang diserahkan beralih ke PVMBG (Bab 9 peraturan);
lisensi repo diputuskan setelah klarifikasi di technical briefing dan dicatat di `docs/adr/`.

## Asisten AI

Penggunaan asisten AI diungkapkan di [`docs/AI_ASSISTANTS.md`](docs/AI_ASSISTANTS.md).
