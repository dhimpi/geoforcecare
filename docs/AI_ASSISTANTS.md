# Pengungkapan penggunaan asisten AI

Wajib lomba (CLAUDE.md §2.3): asisten AI yang dipakai, untuk apa, dan bagian mana. Finalis harus
bisa menjelaskan setiap baris kode; karena itu setiap bagian di bawah wajib ditinjau anggota tim
sebelum penyerahan (kolom "Ditinjau oleh").

GFC sendiri **tidak** memakai LLM di runtime maupun di jalur kritis (CLAUDE.md §9). Asisten AI hanya
dipakai sebagai alat bantu pengembangan.

## Asisten yang dipakai

| Asisten | Model | Antarmuka | Periode |
|---|---|---|---|
| Claude Code (Anthropic) | Claude Opus 5.5 | aplikasi desktop Claude (tab Code) | 2026-12-09 — dan seterusnya, dicatat per sesi di bawah |

## Log penggunaan

### 2026-12-09 — fondasi repo (CLAUDE.md §15–§16 "malam ini")

Instruksi tim: membaca `CLAUDE.md`, menerapkannya, dan membangun ulang repo.

| Bagian | Apa yang dibuat/diubah asisten | Ditinjau oleh |
|---|---|---|
| Migrasi §15 | Memindahkan/menghapus file kosong lama (`backend-rust/`, `frontend-web/`, `gfc-simulator/`, `spatial-data/`), menyimpan ulang `README.md`, `.env.example`, `.gitignore` tanpa BOM | [ISI] |
| File root §5 | `Cargo.toml`, `rust-toolchain.toml`, `.editorconfig`, `.gitattributes`, `.gitleaks.toml`, `deny.toml`, `clippy.toml`, `docker-compose.yml`, `justfile` | [ISI] |
| `crates/gfc-protocol` | Seluruh implementasi codec beacon v1, KDF, pseudonim, rekaman observasi 27 byte, pembungkus BLE; unit test, proptest, test vector + generatornya, target fuzz, benchmark | [ISI] |
| `crates/gfc-protocol/reference/beacon_ref.py` | Implementasi referensi Python independen untuk cek silang test vector | [ISI] |
| `crates/gfc-ffi` | Binding UniFFI (Kotlin) untuk protokol + test vector lewat API FFI | [ISI] |
| `crates/gfc-rpc`, `proto/gfc/v1/ml.proto` | Kontrak gRPC (disalin dari CLAUDE.md §6.6) + klien tonic via Unix socket | [ISI] |
| Kerangka crate lain | `gfc-trust`, `gfc-ledger`, `gfc-exposure`, `gfc-magma`, `gfc-sim` (dokumentasi modul + konstanta/enum kecil) | [ISI] |
| `ml/` | Kerangka paket Python, server gRPC `Health`, codegen stub, test | [ISI] |
| Dokumen | `README.md`, `docs/*.md`, `docs/adr/*`, README per folder | [ISI] |
| CI | `.github/workflows/ci.yml` | [ISI] |

Catatan verifikasi yang dijalankan asisten pada sesi ini (hasil nyata, dapat diulang):
`cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`,
`just protocol-xcheck` (25 vektor positif + 7 negatif cocok dengan implementasi Python independen),
`uv run ruff check`, `uv run pytest`, `cargo bench -p gfc-protocol` (angka di `docs/BENCHMARKS.md`),
gitleaks 8.30.1 (image Docker resmi) pada riwayat Git + working tree (tidak ada temuan),
`docker compose up -d db` + query `ST_DWithin`/`ST_Intersects` (PostgreSQL 18.7, PostGIS 3.7.0).
Yang **tidak** dijalankan: `cargo fuzz` (butuh toolchain nightly), `just audit` (cargo-audit/cargo-deny
belum terpasang), build Android (`just android-lib`, proyek Android belum ada).

### 2026-12-10 — dokumentasi API MAGMA dan klien `gfc-magma`

Instruksi tim: clone repo, memahami peraturan dan dokumentasi API, membuat `.env`, mencatat temuan ke
repo, memeriksa parameter `.env`, lalu mengambil contoh data API (maksimal 5 per endpoint) beserta daftar
lengkap endpoint.

| Bagian | Apa yang dibuat/diubah asisten | Ditinjau oleh |
|---|---|---|
| Dokumen (commit `810e69f`) | PDF peraturan ke `docs/rules/`, `docs/adr/0003-api-magma.md`, pasal di `COMPLIANCE.md` diverifikasi ke PDF, `.env.example`, `.gitignore`, `README.md`, `THIRD_PARTY.md` | [ISI] |
| `crates/gfc-magma` | `config.rs`, `token.rs`, `endpoints.rs`, `client.rs`, `error.rs`, `examples/fetch.rs`, 25 unit test; dependensi ditambah dengan `cargo add` | [ISI] |
| Eksplorasi API | Menjalankan contoh `fetch` lewat adapter: 1 login, 39 permintaan ber-token, 6 permintaan publik, jeda 3 detik; katalog lokal di `data/cache/` (tidak di-commit) | [ISI] |
| `docs/adr/0004-pemakaian-magma.md` | Pemetaan endpoint MAGMA ke fitur dan ke model ML, anggaran kuota (target), aturan zona, usulan perluasan `ml.proto` | [ISI] |

Kredensial: atas permintaan tim, skrip lokal dan adapter membaca `.env` untuk memvalidasi format dan
untuk login. Nilai App ID, Secret Key, dan token tidak pernah ditampilkan, ditulis ke log, atau disimpan
di repo; token ada di `MAGMA_TOKEN_STATE_PATH` (0600, di luar repo). Ini pengecualian terhadap aturan
no. 3 di bawah dan perlu disetujui tim.

Verifikasi yang dijalankan: `cargo fmt --check` dan `cargo clippy --workspace --all-targets -- -D warnings`
(lulus), `cargo test --workspace` (64 lulus, 25 di antaranya `gfc-magma`), rustdoc `gfc-magma` dengan
`-D warnings`, evaluasi lisensi
317 crate terhadap `deny.toml`, dan pemindaian nilai kredensial + token di semua file repo dan riwayat Git
(tidak ada temuan). Yang **tidak** dijalankan: `just check` (`just` belum terpasang), gitleaks dan
`cargo deny`/`cargo audit` (belum terpasang; CI menjalankannya).

## Aturan tim untuk penggunaan berikutnya

1. Catat setiap sesi baru di "Log penggunaan" (tanggal, bagian, ringkasan).
2. Tidak ada kode hasil AI yang di-merge tanpa ditinjau dan dipahami minimal satu anggota tim.
3. Asisten tidak boleh menebak endpoint MAGMA, mengarang angka metrik, atau menyentuh kredensial
   (CLAUDE.md §18); semua angka di dokumen harus berasal dari pengukuran.
