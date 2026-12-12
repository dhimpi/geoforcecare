# CLAUDE.md — GeoForceCare (GFC)

> File ini adalah sumber kebenaran untuk membangun ulang repo GFC. Baca seluruhnya sebelum menulis kode.
> Jika ada konflik antara file ini dan **peraturan resmi lomba** (`docs/rules/Peraturan_MAGMA_API_Hack_2026.pdf`), **peraturan resmi yang menang**. Berhenti dan tanyakan ke manusia bila ragu.
> Bahasa: dokumentasi & UI dalam Bahasa Indonesia; identifier kode, nama crate, dan komentar teknis dalam bahasa Inggris.

---

## 0. TL;DR untuk Claude Code

1. Repo saat ini hanya kerangka kosong. **Bangun ulang** mengikuti struktur di §4 dan langkah migrasi di §15.
2. GFC adalah **infrastruktur kehadiran** (protokol + akar kepercayaan + ledger + mesin keterpaparan), bukan "aplikasi". Semua UI hanyalah klien dari ledger yang sama.
3. **Logika inti hidup di `crates/`** dan tidak tahu framework apa pun. `apps/web` (Laravel Rust, beta) hanya kulit tipis.
4. **Data sains memodelkan manusia, bukan gunung.** Dilarang memprakirakan atau menafsirkan ulang status gunung api.
5. Patuhi §2 (aturan lomba) di setiap baris kode. Pelanggaran = diskualifikasi atau tidak dinilai.
6. Jangan pernah mengarang angka kinerja. Semua metrik harus berasal dari pengukuran yang bisa diulang.

---

## 1. Konteks proyek

- **Lomba:** MAGMA API Hack 2026 (PVMBG / Badan Geologi). Pengembangan 10–13 Desember 2026, penyerahan sebelum 14 Desember 2026 (konfirmasi jam pasti ke panitia).
- **Masalah:** korban di gunung api jatuh bukan karena peringatan tidak ada, tetapi karena peringatan resmi tidak berubah menjadi tindakan dan tidak ada catatan pasti siapa yang ada di zona bahaya. Kasus acuan: erupsi Marapi 3 Desember 2023 — status Level II sejak 2011, radius 3 km, jalur dibuka kembali Juli 2023, 75 pendaki di sekitar kawah, 23 meninggal, data korban simpang siur keesokan harinya.
- **Posisi:** "Menjadi sistem, bukan sistem untuk sistem." GFC memiliki empat lapisan: **Protokol**, **Akar kepercayaan**, **Ledger kehadiran**, **Mesin keterpaparan**. Jaringan (mesh ponsel, ponsel petugas pos, bearer opsional) ada di bawahnya; klien (pendaki, warga KRB, posko SAR/BPBD, booking/asuransi) ada di atasnya.
- **Prinsip jaringan:** tanpa hardware tambahan dan tanpa ketergantungan pihak ketiga komersial. Ponsel pendaki bertukar beacon lewat BLE dalam skema *delay-tolerant networking* (DTN); pendaki yang turun menjadi *data mule*. Satelit/LoRa/tag hanyalah **bearer opsional**, bukan syarat, dan **tidak didemokan sebagai fitur jadi**.
- **EWS 4 pilar (kerangka Early Warnings for All, PBB):**
  - Pilar 1 Pengetahuan risiko — **GFC**: cek rute vs zona resmi saat booking, peta keterpaparan dinamis.
  - Pilar 2 Pemantauan & prakiraan — **PVMBG**: status & rekomendasi MAGMA dipakai **apa adanya**.
  - Pilar 3 Diseminasi — **GFC**: peringatan bertanda tangan menyebar lewat mesh ke jalur tanpa sinyal.
  - Pilar 4 Kesiapan respons — **GFC**: headcount seketika, verifikasi siapa bergerak/diam → prioritas SAR.

---

## 2. Aturan lomba yang TIDAK BOLEH dilanggar (ringkasan; baca PDF resminya)

Simpan PDF peraturan di `docs/rules/` dan rujuk pasalnya di `docs/COMPLIANCE.md`.

### 2.1 API MAGMA
- Semua panggilan API MAGMA **hanya dari backend**. Tidak ada Secret Key/token di frontend, aplikasi Android, log, atau repo.
- **Login maksimal 1 kali per jam.** Token disimpan di server dan dipakai ulang. Guard wajib di kode (lihat §6.5).
- **Wajib caching; interval polling minimal 3 detik.**
- **Hanya endpoint yang ada di dokumentasi resmi** (dibagikan saat technical briefing). **Jangan menebak URL/endpoint.** `MAGMA_BASE_URL` dibiarkan kosong sampai dokumentasi diterima.
- **Dilarang** fuzzing, scanning, load test, atau uji penetrasi terhadap API MAGMA/sistem PVMBG. Semua pengujian keamanan hanya terhadap kode GFC sendiri.

### 2.2 Penyajian informasi kebencanaan
- **Dilarang mengubah, menafsirkan ulang, atau memprakirakan status/tingkat aktivitas gunung api** lalu menyajikannya sebagai status resmi (Bab 8.3). GFC **tidak punya** model prediksi gunung.
- Juri mencocokkan status yang tampil dengan data MAGMA; ketidakcocokan = **tidak memenuhi syarat penilaian** (Bab 8.6).
- Setiap tampilan data MAGMA wajib memuat: sumber **"MAGMA Indonesia, PVMBG"**, waktu terbit, waktu diambil/diterima, dan penyangkalan **"Bukan kanal peringatan resmi PVMBG"**.
- Data cache yang sudah lama **wajib** ditandai "mungkin tidak terkini"; jangan pernah tampil seolah real-time.
- Jangan memakai logo/identitas PVMBG atau Badan Geologi yang menimbulkan kesan aplikasi resmi.
- Perintah evakuasi adalah wewenang BPBD/pemda. GFC **tidak** mengeluarkan instruksi evakuasi sendiri; titik kumpul/jalur evakuasi hanya ditampilkan bila ada sumber resminya, dengan label sumber.
- **Mode LIVE vs SIMULASI dipisah total** (lihat §10).

### 2.3 Komponen & keamanan
- Semua komponen runtime **open source dengan lisensi jelas**. Layanan proprietary (peta, notifikasi, LLM cloud, tunnel) butuh **izin tertulis panitia** atau alternatif open source (Bab 10.5–10.6).
- HTTPS wajib; validasi semua input; tidak ada fungsi admin/unggah tanpa autentikasi.
- Tidak ada kredensial di **riwayat** Git (bukan hanya versi terakhir). Wajib `.env.example`.
- Wajib lampiran hasil audit dependensi (`cargo audit`, `pip-audit`, `npm audit`) dan daftar komponen + lisensi.
- Wajib pengungkapan penggunaan asisten AI (`docs/AI_ASSISTANTS.md`); finalis harus bisa menjelaskan setiap baris kode.

### 2.4 Hak kekayaan intelektual (Bab 9)
- Hak ekonomi atas karya yang diserahkan beralih ke PVMBG. **Jangan buat file `LICENSE` dulu** sampai klarifikasi di briefing. Catat hasil klarifikasi di `docs/adr/`.

---

## 3. Fakta terverifikasi yang memengaruhi desain (per 9 Des 2026)

| Fakta | Dampak |
|---|---|
| Laravel Rust: beta publik sejak 1 Des 2026, butuh Rust ≥ 1.99, dibangun di atas Axum + Tokio, default Inertia + React + TypeScript, ada Reverb (WebSocket), migrasi dikompilasi ke binary, nama `[lib]` wajib `app`. Rilis < 1.0 bisa breaking. Dokumentasi tidak menyebut PostGIS maupun dukungan Cargo workspace. | Logika di `crates/`; `apps/web` dikecualikan dari workspace; spike 2 jam di hari 1; fallback Axum murni. |
| Framework Laravel Rust membundel dokumentasi Markdown yang cocok dengan versinya + `.agents/skills`. | **Claude Code wajib membaca dokumentasi bawaan itu** sebelum memakai API framework; jangan menebak API. |
| iOS: aplikasi hanya boleh mengiklankan nama lokal + UUID layanan; Service/Manufacturer Data ditolak; di latar belakang UUID pindah ke "overflow area" yang hanya terbaca perangkat iOS. | iOS **di luar scope lomba**. Android = pemancar beacon. Catat sebagai roadmap. |
| Android: mode scan LOW_POWER dipaksakan saat aplikasi tidak di foreground; interval tiap mode tidak didokumentasikan. | Wajib foreground service; konsumsi daya **diukur**, bukan diasumsikan. |
| Chronos-2: 120M parameter, Apache-2.0, mendukung kovariat. | Dipakai untuk prakiraan baterai. |
| TabPFN: paket terbaru default ke TabPFN-3.5 (bobot non-komersial); bobot V2 = Apache-2.0 + atribusi. | **Fase 2 saja.** Jika dipakai, wajib dipin ke V2. Jangan install di sprint. |
| Prithvi-EO-2.0 / TerraMind: Apache-2.0. | **Fase 2 saja.** |
| Hubble Network (BLE→satelit): layanan proprietary, uplink-only, ~6 satelit (≥1 kesempatan/hari), komersial baru Amerika Utara; payload kustom maks 13 byte. | Hanya bearer opsional di roadmap. Format 13 byte GFC kompatibel. |
| Kemenhut: platform satu pintu "Ayo ke Taman Nasional" (AKTN) untuk 57 TN + 143 TWA. | Mock booking meniru alur ini; integrasi nyata = roadmap. |

---

## 4. Struktur repo target

```
geoforcecare/
├── CLAUDE.md                  # file ini
├── README.md                  # dokumentasi wajib lomba (lihat §12)
├── .editorconfig              # UTF-8 tanpa BOM, LF
├── .env.example               # wajib; placeholder saja
├── .gitignore  .gitleaks.toml
├── rust-toolchain.toml        # channel stabil ≥ 1.99
├── Cargo.toml                 # workspace: crates/*; exclude apps/web
├── justfile                   # perintah tim (lihat §11)
├── docker-compose.yml         # PostgreSQL + PostGIS lokal
│
├── proto/gfc/v1/ml.proto      # kontrak gRPC Rust ↔ Python (satu-satunya)
│
├── crates/                    # LOGIKA INTI — tanpa dependensi framework web
│   ├── gfc-protocol/          # codec 13 byte, crypto, KDF, ID berotasi
│   │   ├── src/
│   │   ├── tests/vectors.json # test vector emas (dipakai juga oleh Kotlin)
│   │   └── fuzz/              # cargo-fuzz untuk decoder SENDIRI
│   ├── gfc-trust/             # hierarki kunci, sertifikat perangkat, pencabutan,
│   │                          # log transparansi, tanda tangan peringatan
│   ├── gfc-ledger/            # ingest bundel, verifikasi, dedup, tanda terima Merkle
│   ├── gfc-exposure/          # R*-tree, zona resmi, keterpaparan, headcount
│   ├── gfc-magma/             # adapter MAGMA: guard login, cache, atribusi
│   ├── gfc-rpc/               # klien Tonic → layanan ML via Unix socket
│   ├── gfc-ffi/               # binding UniFFI → Kotlin
│   └── gfc-sim/               # simulator pendaki sintetis + replay Marapi (bin)
│
├── apps/web/                  # proyek Laravel Rust (Cargo TERPISAH, lib "app")
│   ├── Cargo.toml  build.rs  .cargo/config.toml
│   ├── src/                   # app.rs, routes/{web,api,channels}.rs,
│   │                          # http/handlers/, http/middleware/, models/, config/
│   ├── database/migrations/   # skema PostGIS via SQL mentah
│   ├── resources/js/pages/    # Inertia React: Live/, Posko/, Pendaki/, Booking/,
│   │                          # Audit/, Evaluasi/, Simulasi/
│   └── tests/
│
├── android/                   # node mesh: Kotlin + Jetpack Compose
│   ├── app/src/main/java/id/geoforcecare/
│   │   ├── mesh/              # foreground service, BLE advertise/scan/GATT, duty-cycle
│   │   ├── dtn/               # bundle store, summary vector, spray-and-wait
│   │   ├── sync/              # WorkManager upload + tanda terima
│   │   ├── trust/             # Android Keystore, verifikasi peringatan
│   │   └── ui/                # layar pendaki
│   ├── app/src/main/jniLibs/  # hasil cargo-ndk (gitignored)
│   └── build.gradle.kts
│
├── ml/                        # data sains: Python 3.12 + uv
│   ├── pyproject.toml  uv.lock
│   ├── src/gfc_ml/
│   │   ├── server.py          # gRPC via Unix domain socket
│   │   ├── battery/           # Chronos-2 + kovariat duty-cycle
│   │   ├── position/          # particle filter graf jalur + DEM
│   │   ├── encounter/         # graf perjumpaan
│   │   ├── response/          # changepoint + survival analysis
│   │   └── anomaly/           # aturan kewajaran + Isolation Forest
│   ├── notebooks/
│   └── tests/
│
├── scenarios/marapi-2023/     # konfigurasi replay SINTETIS + metrik evaluasi
├── data/                      # skrip unduh OSM/DEM + LICENSES.md; file mentah gitignored
├── deploy/                    # Caddyfile, compose produksi
├── docs/
│   ├── rules/                 # PDF peraturan resmi
│   ├── ARCHITECTURE.md  PROTOCOL.md  SECURITY.md
│   ├── COMPLIANCE.md          # pasal → bukti di repo
│   ├── THIRD_PARTY.md         # komponen + versi + sumber + lisensi
│   ├── AI_ASSISTANTS.md
│   ├── adr/                   # catatan keputusan
│   └── audits/                # hasil cargo-audit, pip-audit, npm audit
└── .github/workflows/ci.yml
```

### 4.1 Aturan dependensi antar-crate (wajib dijaga)
```
gfc-protocol   ← tidak bergantung crate GFC lain (no_std-friendly bila mudah)
gfc-trust      ← gfc-protocol
gfc-ledger     ← gfc-protocol, gfc-trust
gfc-exposure   ← (geo, rstar) — tidak bergantung ledger
gfc-magma      ← (reqwest/serde) — tidak bergantung crate GFC lain
gfc-rpc        ← (tonic) + proto/
gfc-ffi        ← gfc-protocol (+ bagian verifikasi gfc-trust)
gfc-sim        ← gfc-protocol, gfc-trust
apps/web       ← semua crate di atas lewat path dependency
```
Tidak ada crate di `crates/` yang boleh mengimpor apa pun dari `apps/web`.

---

## 5. File root (isi awal)

### `Cargo.toml`
```toml
[workspace]
members = ["crates/*"]
exclude = ["apps/web"]
resolver = "3"

[workspace.package]
edition = "2024"
rust-version = "1.99"
publish = false

[workspace.lints.rust]
unsafe_code = "forbid"          # gfc-ffi boleh override ke "deny" + allow terarah

[workspace.lints.clippy]
unwrap_used = "deny"
expect_used = "warn"
```
Tambah dependensi dengan `cargo add` (versi stabil terbaru); jangan menulis versi dari ingatan.

### `rust-toolchain.toml`
```toml
[toolchain]
channel = "stable"
components = ["rustfmt", "clippy"]
targets = ["aarch64-linux-android", "armv7-linux-androideabi", "x86_64-linux-android"]
```
Pastikan `rustc --version` ≥ 1.99.

### `.editorconfig`
```ini
root = true
[*]
charset = utf-8
end_of_line = lf
insert_final_newline = true
trim_trailing_whitespace = true
indent_style = space
indent_size = 4
[*.{ts,tsx,js,json,yml,yaml,toml,md}]
indent_size = 2
```
**Semua file UTF-8 tanpa BOM.** (Repo lama punya BOM di README, `.env.example`, `.gitignore` — hapus.)

### `.env.example`
```dotenv
APP_ENV=local
APP_URL=https://localhost:8443
DATABASE_URL=postgres://gfc:gfc@localhost:5432/geoforcecare

# MAGMA — diisi dari dokumentasi resmi saat briefing. JANGAN menebak.
MAGMA_BASE_URL=
MAGMA_APP_ID=
MAGMA_SECRET_KEY=
MAGMA_CACHE_TTL_SECS=60          # >= 3 (aturan lomba)
MAGMA_STALE_AFTER_SECS=900       # setelah ini UI menandai "mungkin tidak terkini"
MAGMA_TOKEN_STATE_PATH=~/.local/state/gfc/magma_token.json

# Akar kepercayaan — PATH ke file di LUAR repo, bukan nilai kunci.
GFC_ROOT_SIGNING_KEY_PATH=~/.config/gfc/root_ed25519.key
GFC_DEVICE_MASTER_KEY_PATH=~/.config/gfc/device_master.key

# Layanan ML
GFC_ML_SOCKET=/tmp/gfc-ml.sock

# Mode demo
GFC_ENABLE_SIMULATION=true
```
Hapus `REDIS_URL` dan `GFC_ROOT_HMAC_KEY` dari versi lama (lihat §15).

### `.gitignore` (tambahan dari versi lama)
```
/target
apps/web/target
android/app/src/main/jniLibs/
android/.gradle/ android/build/ android/app/build/
ml/.venv/ __pycache__/
data/raw/ data/cache/
*.key
*.pem
```

### `docker-compose.yml`
Satu layanan `db` memakai image resmi PostGIS (PostgreSQL + PostGIS), user/password/db `gfc`/`gfc`/`geoforcecare`, port 5432, volume bernama. Test bawaan Laravel Rust membutuhkan PostgreSQL, jadi `docker compose up -d db` harus jalan sebelum `cargo test` di `apps/web`.

---

## 6. Spesifikasi per crate

### 6.1 `gfc-protocol` — Paket beacon v1 (13 byte = 104 bit)

**Urutan bit: big-endian, MSB-first.** Pack ke `u128`, ambil 104 bit teratas.

| Field | Bit | Isi |
|---|---|---|
| `ver` | 2 | `0b01` untuk v1 |
| `pid` | 32 | ID samaran berotasi: `trunc32(AES-128-ECB(K_id, epoch_u64_be ‖ 0x00×8))` |
| `time` | 7 | ciphertext: 3 bit `epoch & 0b111` + 4 bit menit-dalam-epoch (0–14) |
| `pos` | 16 | ciphertext: 10 bit `seg_no` (0–1023) + 6 bit `offset` (0–63) |
| `status` | 7 | ciphertext: `sos`(1) `moving`(1) `off_trail`(1) `alert_ack`(1) `battery`(3, level 0–7) |
| `mac` | 40 | `trunc40(AES-CMAC(K_mac, mac_input))` |

- **Epoch:** `epoch = floor(unix_secs / 900)` (15 menit). Menit: `floor((unix_secs % 900) / 60)`.
- **Enkripsi (30 bit = time‖pos‖status):** keystream = 30 bit teratas dari `AES-128-ECB(K_enc, pid_be(4) ‖ epoch_u64_be(8) ‖ 0x00 0x00 0x00 0x01)`; XOR.
- **MAC input (encrypt-then-MAC):** `b"GFC1" ‖ ver(1 byte) ‖ pid(4) ‖ ct30 rata kanan dalam 4 byte ‖ epoch_u64_be(8)`. Epoch penuh **tidak dikirim**, hanya ikut dalam MAC.
- **KDF (HKDF-SHA256):**
  - `K_device = HKDF(ikm=K_device_master, salt="GFC/v1/device", info=device_id)` → 16 byte
  - `K_trip = HKDF(ikm=K_device, salt="GFC/v1/trip", info=trip_id)` → 32 byte
  - `K_id | K_enc | K_mac = HKDF(ikm=K_trip, salt="GFC/v1/beacon", info="id"|"enc"|"mac")` → masing-masing 16 byte
- **Posisi:** `seg_no` = indeks segmen dalam graf jalur versi aktif milik gunung pada `trip`. `offset = round(63 × fraksi sepanjang segmen)`. Panjang segmen ≤ 320 m → resolusi ≤ ~5 m. Saat keluar jalur: set `off_trail=1`, isi titik jalur terdekat.
- **Baterai:** `battery_pct ≈ level × 100 / 7`.
- **Verifikasi sisi server:**
  1. Precompute tabel `pid → trip` untuk epoch aktif (epoch relay ± 1).
  2. Rekonstruksi epoch: kandidat di sekitar `rx_time` relay yang 3 bit bawahnya cocok.
  3. Hitung ulang MAC, bandingkan **constant-time** (`subtle`).
  4. Dekripsi field.
  5. Tolak bila: MAC salah, di luar jendela epoch, duplikat `(pid, epoch, minute)`, atau tidak wajar (jarak GPS relay ke posisi klaim > ambang jangkauan BLE; kecepatan mustahil).
- **Klaim keamanan yang boleh ditulis:** peluang pemalsuan buta 2⁻⁴⁰ per percobaan, **dengan** pembatasan verifikasi gagal dan cek kewajaran. Jangan menulis "tidak bisa dipalsukan".
- **Pembungkus BLE (Android):** Manufacturer Specific Data (AD type 0xFF), company ID **0xFFFF** (ID uji). Overhead 4 byte → 17 byte, muat dalam batas 31 byte. Produksi: UUID 16-bit resmi Bluetooth SIG (roadmap).
- **API publik minimal:**
  ```rust
  pub struct BeaconFields { seg_no: u16, offset: u8, sos: bool, moving: bool,
                            off_trail: bool, alert_ack: bool, battery_level: u8,
                            minute: u8 }
  pub fn encode(keys: &BeaconKeys, epoch: u64, f: &BeaconFields) -> [u8; 13];
  pub fn decode_verify(keys: &BeaconKeys, epoch: u64, pkt: &[u8; 13])
      -> Result<BeaconFields, ProtocolError>;
  pub fn pseudonym(keys: &BeaconKeys, epoch: u64) -> u32;
  pub fn derive_device_key(master: &[u8; 32], device_id: &[u8]) -> [u8; 16];
  pub fn derive_trip_keys(k_device: &[u8; 16], trip_id: &[u8]) -> BeaconKeys;
  ```
- **Dependensi:** RustCrypto `aes`, `cmac`, `hkdf`, `sha2`, `subtle`, `zeroize`; `thiserror`; dev: `proptest`, `serde_json`.
- **Test wajib:**
  - Round-trip encode → decode untuk ruang field acak (`proptest`).
  - Flip 1 bit di mana pun → MAC gagal.
  - Replay di epoch lain → ditolak.
  - `tests/vectors.json`: ≥ 20 vektor tetap (kunci, epoch, field, hex paket). **File yang sama dijalankan oleh test Kotlin** di `android/`.
  - `fuzz/`: target `decode_verify` dengan input acak — tidak boleh panic.
  - Benchmark verifikasi (`criterion`) → hasil dicatat di `docs/` sebagai angka terukur.

### 6.2 `gfc-trust` — Akar kepercayaan
- **Kunci akar:** Ed25519 (`ed25519-dalek`). Lomba: dibaca dari file di luar repo (`GFC_ROOT_SIGNING_KEY_PATH`, permission 0600). Produksi (dokumen saja): HSM + threshold 3-dari-5.
- **Kunci wilayah:** Ed25519 per taman nasional, disertifikasi kunci akar.
- **Master perangkat:** 32 byte simetris (`GFC_DEVICE_MASTER_KEY_PATH`) → `K_device` via HKDF (§6.1). Server **tidak menyimpan** `K_trip`; selalu diturunkan.
- **Kredensial perangkat:** ponsel membuat key pair **ECDSA P-256 di Android Keystore**; public key didaftarkan saat aktivasi; server menerbitkan sertifikat ringkas yang ditandatangani kunci wilayah.
- **Pencabutan:** daftar pencabutan perangkat & perjalanan, ditandatangani, punya nomor urut.
- **Log transparansi:** append-only, berantai hash (`entry_hash = SHA-256(prev_hash ‖ canonical(entry))`), *signed tree head* berkala. Setiap penerbitan/pencabutan kunci dan setiap peringatan yang ditandatangani masuk log. Sediakan fungsi verifikasi rantai untuk halaman Audit.
- **Peringatan bertanda tangan (`SignedAlert`):**
  ```text
  fields: alert_id, mode ("LIVE"|"SIMULASI"), source ("MAGMA Indonesia, PVMBG"),
          volcano_code, level_text (VERBATIM), recommendation_text (VERBATIM),
          magma_published_at, gfc_fetched_at, gfc_signed_at, ttl_secs, zone_ref
  signature: Ed25519 atas encoding kanonik (protobuf deterministik atau JSON kanonik)
  ```
  Teks status/rekomendasi **tidak boleh diubah satu karakter pun**. `received_at` diisi oleh perangkat penerima, bukan bagian tanda tangan.
- Semua material kunci di memori memakai `zeroize`.

### 6.3 `gfc-ledger` — Ingest & ledger kehadiran
- **Rekaman observasi dari relay (27 byte):** `beacon(13) ‖ rx_time u32 ‖ rx_lat i32 (1e-7°) ‖ rx_lon i32 ‖ rssi i8 ‖ flags u8`.
- **ID:** `beacon_id = SHA-256(beacon)[..16]`; `observation_id = SHA-256(beacon ‖ relay_device_id ‖ rx_time)[..16]`. Satu beacon bisa punya banyak observasi (bukti posisi tambahan).
- **Batch unggah:** daftar rekaman + `relay_device_id` + tanda tangan ECDSA P-256 perangkat relay atas hash batch.
- **Tanda terima:** server mengembalikan `merkle_root` dari `observation_id` yang diterima + jumlah + `server_time`, ditandatangani Ed25519. Ponsel baru menghapus bundel setelah tanda terima valid (*custody transfer*). Unggahan **idempoten** (ID deterministik).
- **Penyimpanan:** tabel append-only (`REVOKE UPDATE, DELETE`), plus tabel `presence_current` sebagai proyeksi state terkini.
- **Penghitung penolakan** per alasan (`bad_mac`, `replay`, `implausible`, `revoked`, `out_of_window`) — ditampilkan di halaman Audit.

### 6.4 `gfc-exposure` — Mesin keterpaparan
- Zona resmi (poligon dari rekomendasi MAGMA; mis. radius X km dari kawah) disimpan dengan `mode`, `source`, `magma_published_at`.
- Konversi teks rekomendasi → geometri **hanya untuk pola yang jelas** (radius dari titik kawah, perluasan sektoral). Teks asli **selalu** ikut ditampilkan. Bila tidak bisa diparse dengan yakin → tandai "perlu verifikasi manual", jangan menebak.
- Fungsi: `route_exposure(route, zones)` untuk booking; `headcount(zone, mode)`; `exposed_set(zone, posterior)` → ekspektasi jumlah orang terpapar + interval (posterior dari layanan ML).
- Index spasial: `rstar` (R*-tree) in-memory + query PostGIS untuk persistensi.

### 6.5 `gfc-magma` — Adapter MAGMA
- **Isi endpoint hanya setelah dokumentasi resmi diterima.** Sebelum itu: trait `MagmaSource` + implementasi `FixtureSource` (data contoh lokal, berlabel SIMULASI).
- **Guard login:** simpan `last_login_at` & token di `MAGMA_TOKEN_STATE_PATH` (0600). Tolak login bila `< 3600 s` sejak login terakhir — **di kode**, dengan test.
- **Cache:** TTL ≥ 3 s (default 60 s); satu fetch bersama untuk semua request (single-flight).
- **Atribusi:** setiap nilai keluar dibungkus `Attributed<T> { data, source, published_at, fetched_at, stale: bool }`.
- Tidak ada retry agresif; backoff eksponensial; patuhi batas yang ada di dokumentasi.

### 6.6 `gfc-rpc` + `proto/gfc/v1/ml.proto`
Kontrak awal (perluas seperlunya, jangan menduplikasi di tempat lain):
```proto
syntax = "proto3";
package gfc.v1;

service Ml {
  rpc Health(HealthRequest) returns (HealthResponse);
  rpc ForecastBattery(BatteryRequest) returns (BatteryForecast);
  rpc EstimatePositions(PositionRequest) returns (PositionResponse);
  rpc EncounterGroups(EncounterRequest) returns (EncounterResult);
  rpc DetectResponses(ResponseRequest) returns (ResponseResult);
}

message BatteryPoint { int64 t_unix = 1; float level_pct = 2; int32 duty_mode = 3; }
message BatteryRequest { string trip_id = 1; repeated BatteryPoint history = 2;
                         repeated int32 planned_duty_modes = 3; int32 horizon_minutes = 4; }
message BatteryForecast { repeated float p10 = 1; repeated float p50 = 2; repeated float p90 = 3;
                          int64 empty_eta_unix_p50 = 4; string model = 5; }

message Observation { string trip_id = 1; int64 t_unix = 2; int32 seg_no = 3; int32 offset = 4;
                      double rx_lat = 5; double rx_lon = 6; bool off_trail = 7; }
message PositionRequest { string mountain_id = 1; int32 graph_version = 2;
                          repeated Observation observations = 3; int64 at_unix = 4; int32 particles = 5; }
message PositionEstimate { string trip_id = 1; double lat = 2; double lon = 3;
                           double radius_m_p90 = 4; bytes particles_geojson = 5; }
message PositionResponse { repeated PositionEstimate estimates = 1; }

message Contact { string a = 1; string b = 2; int64 t_unix = 3; int32 rssi = 4; }
message EncounterRequest { repeated Contact contacts = 1; }
message Group { repeated string trip_ids = 1; }
message EncounterResult { repeated Group groups = 1; }

message ResponseRequest { string alert_id = 1; int64 alert_unix = 2; repeated Observation observations = 3; }
message TripResponse { string trip_id = 1; bool moved_away = 2; int64 change_unix = 3; }
message ResponseResult { repeated TripResponse trips = 1; bytes km_curve_json = 2; }

message HealthRequest {}
message HealthResponse { string status = 1; repeated string models = 2; }
```
Transport: **Unix domain socket** (`GFC_ML_SOCKET`). Stub Rust via `tonic` build (pakai `protoc-bin-vendored` agar tim tidak perlu instal protoc); stub Python via `grpcio-tools`.

### 6.7 `gfc-ffi` — Jembatan ke Android
- UniFFI (proc-macro) mengekspos: `encode`, `decode_verify`, `pseudonym`, `derive_trip_keys`, verifikasi `SignedAlert`, encoding rekaman observasi.
- Build: `cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o android/app/src/main/jniLibs build -p gfc-ffi --release`; binding Kotlin dari `uniffi-bindgen`. Bungkus di `just android-lib`.
- Satu-satunya crate yang boleh `unsafe` (dari makro UniFFI); dokumentasikan alasannya.

### 6.8 `gfc-sim` — Simulator & replay
- Biner yang membangkitkan pendaki **sintetis** pada graf jalur, mengenkripsi beacon dengan `gfc-protocol` yang sama, mensimulasikan perjumpaan BLE, data mule, dan peringatan.
- Skenario dari `scenarios/<nama>/scenario.toml` (jumlah pendaki, jam, zona sintetis, waktu peringatan, probabilitas respons, pola baterai).
- Mode serangan untuk demo: `--inject-forged`, `--inject-replay`, `--inject-relay-far`.
- Output dikirim ke endpoint ingest **dengan `mode=SIMULASI`**.

---

## 7. `apps/web` — Laravel Rust

### 7.1 Membuat proyek
1. Instal Laravel CLI mengikuti dokumentasi resmi Laravel Rust (butuh Rust ≥ 1.99, Node.js, Git).
2. Dari folder `apps/`, buat aplikasi Rust bernama `web` (pilih Rust, atau `--rust`). **Biarkan `[lib] name = "app"`.**
3. Pastikan `apps/web` **tidak** menjadi member workspace root (`exclude` di `Cargo.toml` root). Periksa `apps/web/.cargo/config.toml` (direktori build bersama) agar tidak bentrok dengan `target/` root.
4. Tambah path dependency ke `../../crates/gfc-*`.
5. **Sebelum memakai API framework apa pun, baca dokumentasi Markdown yang dibundel framework dan `.agents/skills` di proyek ini.** Jangan menebak nama fungsi/makro.

### 7.2 Spike hari 1 (maks. 2 jam) — kriteria lulus
- `laravel dev` jalan, halaman Inertia React tampil.
- Path dependency ke `crates/gfc-protocol` berhasil dikompilasi dan dipanggil dari handler.
- Query PostGIS lewat SQL mentah (`ST_DWithin`/`ST_Intersects`) berhasil dari handler.
- Panggilan `gfc-rpc` ke layanan ML lewat Unix socket berhasil.
**Gagal salah satu → beralih ke kulit Axum murni** (`apps/web-axum`) dengan React + Vite terpisah. Logika inti tidak berubah. Catat keputusan di `docs/adr/0001-web-shell.md`.

### 7.3 Route (prefix `/api` untuk stateless)
| Method | Path | Fungsi | Auth |
|---|---|---|---|
| POST | `/api/v1/gfc/bundles` | Ingest batch observasi relay | Tanda tangan perangkat |
| GET | `/api/v1/gfc/sync` | Peringatan bertanda tangan + pencabutan + zona + versi graf | Tanda tangan perangkat |
| POST | `/api/v1/gfc/devices/activate` | Aktivasi perangkat untuk trip (daftarkan public key) | Token booking |
| POST | `/api/v1/gfc/booking/check` | Cek keterpaparan rute | Publik (rate limited) |
| GET | `/api/v1/gfc/live/status` | Status MAGMA apa adanya + atribusi | Publik |
| GET | `/api/v1/gfc/audit/log` | Log transparansi + signed tree head | Publik |
| — | Web (Inertia) | Live, Posko, Booking, Audit, Evaluasi, Simulasi | Sesi + RBAC |

Batas ukuran body ketat (mis. 256 KB untuk bundel), rate limit per perangkat & IP, validasi semua field.

### 7.4 Skema database (migrasi SQL mentah, PostGIS, SRID 4326)
```sql
CREATE EXTENSION IF NOT EXISTS postgis;

CREATE TABLE mountains (id text PRIMARY KEY, name text NOT NULL, crater geometry(Point,4326));
CREATE TABLE trail_segments (
  mountain_id text REFERENCES mountains(id), graph_version int, seg_no int CHECK (seg_no BETWEEN 0 AND 1023),
  geom geometry(LineString,4326) NOT NULL, length_m real NOT NULL,
  PRIMARY KEY (mountain_id, graph_version, seg_no));
CREATE TABLE trips (
  id uuid PRIMARY KEY, booking_token text UNIQUE NOT NULL,   -- BUKAN NIK
  mountain_id text REFERENCES mountains(id), planned_route geometry(LineString,4326),
  mode text NOT NULL CHECK (mode IN ('LIVE','SIMULASI')),
  status text NOT NULL, created_at timestamptz DEFAULT now(), closed_at timestamptz);
CREATE TABLE devices (
  id uuid PRIMARY KEY, kind text NOT NULL, public_key bytea NOT NULL,
  trip_id uuid REFERENCES trips(id), activated_at timestamptz, revoked_at timestamptz);
CREATE TABLE observations (               -- append-only
  id bytea PRIMARY KEY, beacon_id bytea NOT NULL, trip_id uuid, epoch bigint, minute smallint,
  seg_no int, seg_offset smallint, status_bits smallint,
  relay_device_id uuid, rx_time timestamptz NOT NULL, rx_geom geometry(Point,4326), rssi smallint,
  verified boolean NOT NULL, reject_reason text, mode text NOT NULL,
  ingested_at timestamptz DEFAULT now());
CREATE TABLE presence_current (
  trip_id uuid PRIMARY KEY REFERENCES trips(id), last_seen timestamptz, last_geom geometry(Point,4326),
  battery_level smallint, flags smallint, mode text NOT NULL);
CREATE TABLE zones (
  id uuid PRIMARY KEY, mode text NOT NULL, source text NOT NULL, volcano_code text,
  level_text text, recommendation_text text, geom geometry(MultiPolygon,4326),
  parse_confidence text NOT NULL, magma_published_at timestamptz, fetched_at timestamptz);
CREATE TABLE signed_alerts (id uuid PRIMARY KEY, mode text NOT NULL, payload bytea NOT NULL,
  signature bytea NOT NULL, signed_at timestamptz NOT NULL, ttl_secs int NOT NULL);
CREATE TABLE transparency_log (seq bigserial PRIMARY KEY, prev_hash bytea NOT NULL,
  entry jsonb NOT NULL, entry_hash bytea NOT NULL, created_at timestamptz DEFAULT now());
CREATE TABLE receipts (id uuid PRIMARY KEY, device_id uuid, merkle_root bytea, accepted int,
  signed_at timestamptz, signature bytea);
-- Cabut UPDATE/DELETE untuk role aplikasi pada observations & transparency_log.
```
Indeks GiST pada semua kolom geometri; indeks `(trip_id, rx_time)` pada observations.

### 7.5 Halaman (resources/js/pages)
- **Live/** — daftar gunung dari MAGMA **apa adanya**: level, rekomendasi, sumber, waktu terbit, waktu diambil, lencana "mungkin tidak terkini", penyangkalan.
- **Posko/** — peta MapLibre + deck.gl: zona resmi, awan probabilitas posisi, headcount, daftar prioritas, non-responder, prakiraan baterai.
- **Booking/** — mock alur AKTN: pilih jalur → hasil cek keterpaparan → peringatan sebelum naik.
- **Audit/** — log transparansi + verifikasi rantai di browser, daftar pencabutan, penghitung penolakan per alasan.
- **Evaluasi/** — metrik replay (lihat §10.3).
- **Simulasi/** — kontrol skenario (jalankan replay Marapi, suntik serangan), **watermark SIMULASI** di setiap layar.
- Peta: MapLibre GL JS + deck.gl, tile **self-host PMTiles** dari data OSM (atribusi OSM wajib). Tidak memakai layanan peta proprietary.

---

## 8. `android/` — Node mesh

- **Kotlin + Jetpack Compose.** Jangan Flutter untuk lapisan BLE/DTN (plugin populer hanya peran central; advertising + foreground service butuh native).
- **Izin:** `BLUETOOTH_SCAN`, `BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`, lokasi (untuk GPS), `FOREGROUND_SERVICE` + tipe yang sesuai (`connectedDevice`, `location`), notifikasi. Minta dengan alasan jelas dalam Bahasa Indonesia.
- **Foreground service `MeshService`:** advertise beacon (Manufacturer Data 0xFFFF), scan, server/klien GATT untuk tukar bundel.
- **Duty-cycle adaptif (state machine):**
  | Mode | Pemicu | Perilaku |
  |---|---|---|
  | Camp | Sensor gerak diam > 20 menit | Advertise jarang, scan pendek, GPS mati |
  | Trek | Gerak/langkah terdeteksi | Advertise rutin, scan rendah, GPS per perubahan segmen |
  | Burst | Peer baru terdeteksi | Scan rapat beberapa detik untuk tukar bundel |
  | Siaga | Peringatan bertanda tangan aktif / SOS | Duty tertinggi, GPS lebih sering |
  | Cadangan | Baterai < ambang | Berhenti me-relay; beacon SOS jarang |
  | Gateway | Perangkat petugas pos | Scan terus, unggah langsung |
  Target desain: **overhead ≤ 3%/jam di mode Trek** — wajib **diukur** di ≥ 3 model ponsel. Log baterai dikumpulkan untuk evaluasi Chronos-2 (data nyata).
- **DTN:** bundle store (Room/SQLite), TTL 48 jam, batas ukuran, prioritas SOS > alert_ack > posisi terbaru per pid > sisanya; tukar *summary vector* (Bloom filter ID) saat berjumpa; *spray-and-wait* dengan L salinan.
- **Sinkronisasi:** WorkManager dengan syarat jaringan + callback konektivitas di service; unggah batch bertanda tangan → simpan tanda terima → hapus bundel. `GET /api/v1/sync` untuk mengambil peringatan/pencabutan/zona lalu menyebarkannya ke peer.
- **Peringatan:** hanya tampilkan `SignedAlert` dengan tanda tangan valid & belum kedaluwarsa; tampilkan sumber, waktu terbit, **waktu diterima**, penyangkalan, dan watermark bila `mode=SIMULASI`.
- **Kunci:** ECDSA P-256 di Android Keystore; `K_trip` disimpan terbungkus kunci Keystore.
- **Test:** jalankan `crates/gfc-protocol/tests/vectors.json` lewat binding UniFFI — hasil harus identik dengan Rust.
- **iOS di luar scope.** Jangan buat proyek iOS.

---

## 9. `ml/` — Data sains

- **Tooling:** Python 3.12, `uv`, `ruff`, `pytest`. Paket: `torch`, `chronos-forecasting`, `numpy`, `numba`, `ruptures`, `lifelines`, `networkx`, `scikit-learn`, `grpcio`, `grpcio-tools`, `shapely`, `pyproj`.
- **Model & lisensi (catat di `THIRD_PARTY.md`):**
  | Modul | Metode | Lisensi |
  |---|---|---|
  | `battery/` | Chronos-2 dengan kovariat masa depan = jadwal duty-cycle | Apache-2.0 (verifikasi ID model di kartu model Hugging Face resmi) |
  | `position/` | Particle filter di graf jalur + DEM, model kecepatan lereng Tobler | kode sendiri |
  | `encounter/` | Komunitas pada graf kontak BLE (NetworkX) | BSD-3 |
  | `response/` | Changepoint (`ruptures`) + Kaplan-Meier/Cox (`lifelines`) | BSD-2 / MIT |
  | `anomaly/` | Aturan kewajaran + Isolation Forest | BSD-3 |
- **Fase 2 (jangan diinstal sekarang):** TabPFN (wajib pin V2), Prithvi-EO-2.0 / TerraMind.
- **Tidak ada LLM di jalur kritis.** Briefing posko dibuat dari template dengan field resmi apa adanya.
- **Larangan keras:** tidak ada model yang memprediksi status, erupsi, atau tingkat aktivitas gunung.
- `server.py` melayani `proto/gfc/v1/ml.proto` di Unix socket; model dimuat sekali saat start; health check melaporkan model yang aktif.
- Notebook hanya untuk eksperimen dan figur; logika produksi ada di `src/`.

---

## 10. Data, mode, dan evaluasi

### 10.1 Data geospasial (`data/`)
- Jalur pendakian dari OpenStreetMap (ODbL) → graf segmen ≤ 320 m, maks 1024 segmen per gunung per versi.
- DEM: DEMNAS (BIG) atau Copernicus GLO-30 — **cek lisensi dulu**, catat di `data/LICENSES.md`.
- Hanya skrip unduh/olah yang di-commit; file mentah di `data/raw/` (gitignored).

### 10.2 LIVE vs SIMULASI
- Kolom `mode` wajib di semua tabel yang relevan. Query LIVE **tidak pernah** membaca baris SIMULASI dan sebaliknya — tulis test untuk ini.
- UI SIMULASI selalu memakai watermark dan zona sintetis berlabel.
- Mode LIVE hanya menampilkan data MAGMA apa adanya. Tidak ada status "hasil GFC".

### 10.3 Skenario `scenarios/marapi-2023/` (SINTETIS)
- 75 pendaki sintetis, zona sintetis radius 3 km dari titik kawah, peringatan pada waktu T.
- Tidak memakai data pribadi korban nyata.
- **Metrik yang dilaporkan (semua hasil pengukuran):**
  - waktu sampai headcount pasti
  - recall keterpaparan saat booking & saat peringatan
  - tingkat penolakan beacon palsu/replay/relay-jauh dan tingkat lolos beacon asli
  - latensi deteksi non-responder; kurva Kaplan-Meier waktu respons
  - galat prakiraan baterai (MAE/CRPS) pada log baterai nyata ponsel tim
  - overhead daya per mode (ponsel nyata)
  - throughput verifikasi beacon (`criterion`)

### 10.4 Skenario demo untuk juri
| # | Uji | Bukti |
|---|---|---|
| T1 | Booking rute menembus zona resmi | Peringatan sebelum naik |
| T2 | Suntik beacon palsu + replay | Ditolak; penghitung Audit naik |
| T3 | 2–3 ponsel Android mode pesawat (BLE aktif) saling relay; satu "turun" ke Wi-Fi | Unggah otomatis + tanda terima; dashboard terisi dengan waktu tertunda yang jujur |
| T4 | Peringatan bertanda tangan menyebar ke ponsel offline; versi yang diubah | Asli tampil, yang diubah ditolak |
| T5 | Replay Marapi 75 pendaki + peringatan | Headcount seketika, non-responder, prioritas SAR |
| T6 | Ubah mode duty-cycle | Prakiraan Chronos-2 bergeser |

**Jangan diklaim:** satelit sebagai fitur jadi, dukungan iOS, "menyelamatkan X nyawa", status gunung hasil prediksi GFC.

---

## 11. Perintah tim (`justfile`)

| Resep | Isi |
|---|---|
| `just setup` | cek versi Rust ≥ 1.99, `uv sync` di `ml/`, `npm ci` di `apps/web`, `docker compose up -d db` |
| `just dev` | jalankan layanan ML + `laravel dev` di `apps/web` |
| `just test` | `cargo test --workspace`, test `apps/web`, `uv run pytest`, test Android (unit + vectors) |
| `just check` | `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `ruff check`, `ruff format --check`, `gitleaks detect` |
| `just audit` | `cargo audit`, `cargo deny check licenses advisories`, `pip-audit`, `npm audit` → simpan ke `docs/audits/` |
| `just proto` | generate stub Rust & Python dari `proto/` |
| `just android-lib` | `cargo ndk …` + `uniffi-bindgen` → `android/` |
| `just sim scenario=marapi-2023` | jalankan `gfc-sim` |
| `just fuzz` | `cargo fuzz run decode_verify -- -max_total_time=600` |
| `just bench` | `cargo bench -p gfc-protocol` → catat hasil |
| `just demo` | seed data SIMULASI + jalankan semua untuk demo lokal |

CI (`.github/workflows/ci.yml`): `just check`, `just test`, `just audit`, gitleaks pada **seluruh riwayat**.

---

## 12. Dokumen wajib (`docs/` + README)

- **README.md:** nama, masalah, solusi, fitur, **cara memakai API MAGMA** (endpoint apa, cache, atribusi), arsitektur singkat, teknologi, instalasi (`just setup && just demo`), akun demo per peran, link video, penyangkalan resmi, batasan yang diketahui (iOS, satelit, data sintetis).
- **ARCHITECTURE.md:** 3 lapis (klien / inti / jaringan), aliran data, LIVE vs SIMULASI.
- **PROTOCOL.md:** spesifikasi §6.1 lengkap + contoh vektor.
- **SECURITY.md:** lapisan keamanan + threat model (§13).
- **COMPLIANCE.md:** tabel pasal peraturan → lokasi bukti di repo (file/test).
- **THIRD_PARTY.md:** setiap komponen (crate, paket Python, npm, model, data, image Docker): nama, versi, sumber, lisensi.
- **AI_ASSISTANTS.md:** asisten AI yang dipakai, untuk apa, dan bagian mana; tegaskan tim meninjau dan memahami semua kode.
- **adr/:** satu file per keputusan (shell web, lisensi pasca-briefing, pilihan DEM, dll).
- **audits/:** keluaran mentah audit dependensi bertanggal.

---

## 13. Keamanan — lapisan & threat model

**Lapisan:** (A) protokol encrypt-then-MAC + ID berotasi + jendela epoch; (B) akar kepercayaan Ed25519, kredensial perangkat P-256 di Keystore, pencabutan, log transparansi; (C) TLS 1.3 (`rustls`), autentikasi tanda tangan perangkat, unggahan idempoten, tanda terima Merkle, rate limit, batas body, validasi input, RBAC, 2FA untuk admin; (D) peringatan bertanda tangan + TTL; (E) privasi: NIK tidak masuk ledger (hanya `booking_token`), enkripsi saat tersimpan, retensi terbatas (data perjalanan dihapus setelah periode retensi; sisakan agregat anonim), persetujuan saat booking, log akses, rencana DPIA; (F) kepatuhan lomba (§2).

| Ancaman | Mitigasi |
|---|---|
| Beacon palsu | MAC 40 bit + batas verifikasi gagal + deteksi anomali |
| Replay / relay dari lokasi lain | Jendela epoch + cek jarak GPS relay vs posisi klaim |
| Peringatan palsu | Ed25519 + TTL; ponsel menolak yang tidak valid |
| Pelacakan pendaki | ID berotasi per 15 menit + payload terenkripsi |
| Farming kredit relay / akun bodong | Kredit hanya untuk observasi valid & pertama, terikat booking |
| Relay jahat membuang data | Spray-and-wait (multi-salinan) + batch bertanda tangan |
| Penyalahgunaan orang dalam | Log transparansi + RBAC + log akses |
| Kunci akar bocor | Offline/terpisah, threshold (produksi), prosedur rotasi |
| DoS ingest | Rate limit, batas body, verifikasi murah sebelum kerja mahal |

**Pengujian:** unit, `proptest`, `cargo-fuzz` pada decoder **milik sendiri**, test negatif untuk setiap alasan penolakan. **Tidak pernah** terhadap MAGMA/PVMBG.

---

## 14. Konvensi kode

- Rust edition 2024; `thiserror` untuk error library, tanpa `unwrap()` di kode non-test; perbandingan rahasia selalu constant-time; material kunci `zeroize`.
- Tidak ada `println!` untuk data sensitif; log terstruktur (`tracing`) tanpa kunci, token, booking token, atau koordinat presisi di level info.
- Semua waktu disimpan UTC; UI menampilkan WIB/WITA/WIT sesuai lokasi gunung.
- Teks status/rekomendasi MAGMA disimpan & ditampilkan **byte-for-byte** apa adanya.
- Commit kecil dan jelas; jangan commit file hasil build, data mentah, kunci, atau `.env`.
- Setiap fitur baru: tambah test + perbarui `COMPLIANCE.md` bila menyentuh aturan lomba.
- File UTF-8 tanpa BOM, LF.

---

## 15. Migrasi dari repo lama

Repo lama berisi 15 file; 7 file `.rs` kosong; tidak ada `Cargo.toml`.

| Lama | Tindakan |
|---|---|
| `README.md` | Pertahankan penyangkalan; simpan ulang tanpa BOM; perluas sesuai §12 |
| `.env.example` | Ganti dengan versi §5 (hapus `REDIS_URL`, `GFC_ROOT_HMAC_KEY`; kosongkan `MAGMA_BASE_URL`) |
| `.gitignore` | Simpan ulang tanpa BOM + tambahan §5 |
| `backend-rust/src/network/bundle_ingest.rs` | → `crates/gfc-ledger/src/ingest.rs` |
| `backend-rust/src/ews/signed_alert.rs` | → `crates/gfc-trust/src/alert.rs` |
| `backend-rust/src/ews/response_readiness.rs` | → headcount di `crates/gfc-exposure`; analitik respons di `ml/src/gfc_ml/response/` |
| `backend-rust/src/datascience/chronos_battery.rs` | → `ml/src/gfc_ml/battery/` (Python) |
| `backend-rust/src/datascience/particle_filter.rs` | → `ml/src/gfc_ml/position/` |
| `backend-rust/src/datascience/encounter_graph.rs` | → `ml/src/gfc_ml/encounter/` |
| `backend-rust/src/datascience/survival_analysis.rs` | → `ml/src/gfc_ml/response/` |
| `frontend-web/` | Hapus; frontend ada di `apps/web/resources/js/` |
| `gfc-simulator/` | → `crates/gfc-sim/` |
| `spatial-data/` | → `data/` |
| `docs/` | Isi sesuai §12 |

Setelah migrasi: hapus folder lama yang kosong, jalankan `gitleaks detect` pada seluruh riwayat.

---

## 16. Urutan kerja (sprint)

**Malam ini (9 Des) — fondasi, tanpa logika bisnis:**
1. Migrasi §15, file root §5, workspace + crate kosong yang bisa dikompilasi, `proto/`, `ml/` kerangka, dokumen kerangka, CI.
2. `gfc-protocol` lengkap dengan test vector, proptest, fuzz target (bebas dari API MAGMA, aman dikerjakan sebelum briefing).
3. `docker compose up -d db` + `just check` hijau.

**Hari 1 (10 Des):** technical briefing → isi `gfc-magma` dari dokumentasi resmi, klarifikasi lisensi/HKI & Cloudflare/tunnel; spike Laravel Rust (§7.2); `gfc-trust` dasar; skema DB §7.4.
**Hari 2 (11 Des):** `gfc-ledger` + endpoint ingest/sync; `gfc-exposure` + cek booking; Android: advertise/scan + GATT antar 2 ponsel; ML: particle filter + Chronos-2 di server gRPC.
**Hari 3 (12 Des):** peringatan bertanda tangan lewat mesh; halaman Posko/Live/Audit; `gfc-sim` + replay Marapi; survival analysis; mulai ukur daya.
**Hari 4 (13 Des):** pengerasan keamanan, fuzz & bench, `just audit`, lengkapi dokumen wajib, rekam video T1–T6, cek ulang §2 satu per satu, tag rilis.

**Definition of Done tiap fitur:** test lulus, `just check` hijau, tidak melanggar §2, dicatat di `COMPLIANCE.md`/`THIRD_PARTY.md` bila relevan.

---

## 17. Pertanyaan terbuka (catat jawabannya di `docs/adr/`)

1. Ruang lingkup pengalihan hak ekonomi (Bab 9) dan lisensi repo.
2. Apakah Cloudflare Tunnel/hosting tertentu diizinkan, atau wajib alternatif open source (Caddy + VPS).
3. Endpoint, kuota, dan format resmi API MAGMA; apakah ada data zona KRB/geometri resmi atau hanya teks rekomendasi.
4. Apakah analisis riset di luar aplikasi (notebook) tentang data aktivitas gunung diperbolehkan — default: **tidak** dimasukkan ke aplikasi.
5. Jam pasti batas penyerahan dan format video.

---

## 18. Hal yang DILARANG untuk Claude Code

- Menebak endpoint MAGMA, menjalankan request ke MAGMA di luar adapter, atau menguji keamanan sistem PVMBG.
- Menulis model/fitur yang memprediksi status, erupsi, lahar, atau tingkat aktivitas gunung.
- Mengubah teks status/rekomendasi resmi.
- Menyimpan kunci, token, atau `.env` di repo; menulis kunci di log.
- Menambah layanan/komponen proprietary tanpa mencatat & meminta konfirmasi manusia.
- Menambah Redis, satelit, iOS, LLM cloud, TabPFN, atau Prithvi di sprint ini.
- Mengarang angka metrik, hasil benchmark, atau statistik. Angka yang belum diukur ditulis sebagai "target" atau "[BELUM DIUKUR]".
- Mencampur data LIVE dan SIMULASI di satu tampilan.
