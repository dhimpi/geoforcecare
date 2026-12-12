# Komponen pihak ketiga

Wajib lomba (CLAUDE.md §2.3; KTK §10 dan PK §6.5, lihat `docs/rules/`): semua komponen runtime open source dengan lisensi jelas;
layanan proprietary hanya dengan izin tertulis panitia. Versi di bawah adalah versi **terkunci**
(`Cargo.lock`, `ml/uv.lock`) per 2026-12-09 (dependensi `gfc-magma` per 2026-12-10); lisensi dibaca dari metadata paket (`cargo metadata`,
metadata wheel Python) dan kartu model Hugging Face resmi. Diperbarui setiap dependensi berubah;
pemeriksaan otomatis: `just audit` (`cargo deny check licenses advisories`, `pip-audit`).

## Rust — dependensi langsung (crate di `crates/`)

| Crate | Versi | Lisensi | Jenis | Dipakai oleh |
|---|---|---|---|---|
| aes | 0.9.4 | MIT OR Apache-2.0 | runtime | gfc-protocol |
| cmac | 0.8.0 | MIT OR Apache-2.0 | runtime | gfc-protocol |
| hkdf | 0.13.0 | MIT OR Apache-2.0 | runtime | gfc-protocol |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | runtime | gfc-protocol |
| subtle | 2.6.1 | BSD-3-Clause | runtime | gfc-protocol |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | runtime | gfc-protocol, gfc-magma |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | runtime | gfc-protocol, gfc-ffi, gfc-magma |
| reqwest | 0.13.5 | MIT OR Apache-2.0 | runtime | gfc-magma — HTTPS ke API MAGMA; TLS rustls 0.23.48 (Apache-2.0 OR ISC OR MIT) + aws-lc-rs 1.19.0 (ISC AND (Apache-2.0 OR ISC)), sertifikat via rustls-platform-verifier 0.7.1 (MIT OR Apache-2.0) |
| serde / serde_json | 1.0.230 / 1.0.157 | MIT OR Apache-2.0 | runtime | gfc-magma (respons login, state token, model respons JSON; fitur `rc`) |
| roxmltree | 0.21.2 | MIT OR Apache-2.0 | runtime | gfc-magma — membaca feed Atom dan CAP 1.2 (DTD ditolak) |
| tokio | 1.54.1 | MIT | runtime | gfc-magma (fitur `rt`, `sync`, `time`, `macros`: poller latar belakang, jeda antar-request) |
| uniffi | 0.33.0 | MPL-2.0 | runtime | gfc-ffi |
| tonic | 0.14.9 | MIT | runtime | gfc-rpc |
| tonic-prost | 0.14.9 | MIT | runtime | gfc-rpc |
| prost | 0.14.6 | Apache-2.0 | runtime | gfc-rpc |
| tonic-prost-build | 0.14.9 | MIT | build | gfc-rpc |
| protoc-bin-vendored | 3.3.0 | MIT (membundel `protoc` Google, BSD-3-Clause) | build | gfc-rpc |
| criterion | 0.8.2 | Apache-2.0 OR MIT | dev | gfc-protocol |
| proptest | 1.12.0 | MIT OR Apache-2.0 | dev | gfc-protocol |
| serde / serde_json | 1.0.230 / 1.0.157 | MIT OR Apache-2.0 | dev | gfc-protocol, gfc-ffi |
| tokio | 1.54.1 | MIT | dev | gfc-rpc, gfc-magma |
| dotenvy | 0.15.7 | MIT | dev | gfc-magma (contoh `fetch` membaca `.env`) |
| libfuzzer-sys | 0.4.13 | (MIT OR Apache-2.0) AND NCSA | fuzz | `crates/gfc-protocol/fuzz` |

Seluruh graf (317 crate pihak ketiga untuk semua target/platform, per 2026-12-10) memakai lisensi
permisif: MIT/Apache-2.0 (mayoritas), ISC (antara lain kripto TLS aws-lc-rs/aws-lc-sys), BSD-2/3-Clause,
Zlib, Unicode-3.0, Unlicense-OR-MIT, dan MPL-2.0 (UniFFI dan sebagian dependensinya; copyleft lemah
tingkat file, tidak mengubah lisensi kode GFC). Daftar yang diizinkan ditegakkan oleh `deny.toml`.
Pemeriksaan 2026-12-10: ekspresi lisensi dari `cargo metadata --all-features` dievaluasi terhadap
daftar izin `deny.toml`, tanpa temuan (cargo-deny belum terpasang lokal; CI menjalankannya).

## Python — `ml/` (Python 3.12, uv)

| Paket | Versi | Lisensi | Jenis |
|---|---|---|---|
| chronos-forecasting | 3.0.0 | Apache-2.0 | runtime |
| torch (indeks CPU-only) | 2.15.0+cpu | Apache-2.0 AND Apache-2.0 WITH LLVM-exception AND BSD-2-Clause AND BSD-3-Clause AND BSL-1.0 AND ISC AND MIT AND Zlib | runtime |
| numpy | 2.5.5 | BSD-3-Clause AND 0BSD AND MIT AND Zlib AND CC0-1.0 | runtime |
| numba | 0.68.1 | BSD (metadata: "BSD License") | runtime |
| scikit-learn | 1.9.1 | BSD-3-Clause | runtime |
| networkx | 3.7 | BSD-3-Clause | runtime |
| ruptures | 1.1.10 | BSD (metadata: "BSD License") | runtime |
| lifelines | 0.30.3 | MIT | runtime |
| shapely | 2.2.0 | BSD-3-Clause | runtime |
| pyproj | 3.8.0 | MIT | runtime |
| grpcio | 1.86.0 | Apache-2.0 | runtime |
| protobuf | 7.36.2 | BSD-3-Clause | runtime |
| grpcio-tools | 1.86.0 | Apache-2.0 | dev |
| pytest | 9.2.0 | MIT | dev |
| ruff | 0.17.6 | MIT | dev |
| pip-audit | 2.10.1 | Apache-2.0 | dev |
| cryptography (hanya `just protocol-xcheck`, tidak ada di `uv.lock`) | terbaru saat dijalankan | Apache-2.0 OR BSD-3-Clause | dev |

Catatan: metadata wheel `numba`, `ruptures` hanya menyebut "BSD License"; varian pasti dicek ulang di
repositori sumbernya saat `just audit` Hari 4. Transitif lengkap ada di `ml/uv.lock`.

## Web (npm) - `apps/web/resources/js`

| Paket | Versi | Lisensi | Dipakai untuk |
|---|---|---|---|
| qrcode | 1.5.4 | MIT | QR Code aktivasi perangkat di `OperatorPanel` (payload tanpa token/kunci privat) |
| @types/qrcode | 1.5.6 | MIT | dev, tipe TypeScript untuk `qrcode` |
| @fontsource/inter | 5.3.2 | SIL OFL 1.1 | font Inter, dibundel dan disajikan aplikasi sendiri |
| @fontsource/space-grotesk | 5.3.1 | SIL OFL 1.1 | font Space Grotesk, dibundel |
| @fontsource/jetbrains-mono | 5.3.1 | SIL OFL 1.1 | font JetBrains Mono, dibundel |
| @fontsource/instrument-sans | 5.3.1 | SIL OFL 1.1 | font Instrument Sans (bawaan kerangka Laravel Rust), dibundel |
| @fontsource/instrument-serif | 5.3.1 | SIL OFL 1.1 | font Instrument Serif (bawaan kerangka Laravel Rust), dibundel |

## Model

| Model | ID resmi | Lisensi | Status |
|---|---|---|---|
| Chronos-2 (119,5 juta parameter) | `amazon/chronos-2` (Hugging Face) | Apache-2.0 (diverifikasi dari kartu model resmi, 2026-12-09) | base model untuk prakiraan baterai |
| Chronos-2 Battery Mesh (119,5 juta parameter) | `rafiqalhaa/chronos2-battery-mesh` (Hugging Face) | Apache-2.0 (fine-tune `amazon/chronos-2`, diverifikasi dari metadata HF & kartu model, 2026-12-12) | dipakai di `ml/src/gfc_ml/battery/` untuk prakiraan baterai (`ForecastBattery`) |
| TabPFN | — | bobot V2 Apache-2.0 + atribusi; versi terbaru non-komersial | **Fase 2, tidak dipasang** (wajib pin V2 bila dipakai) |
| Prithvi-EO-2.0 / TerraMind | — | Apache-2.0 | **Fase 2, tidak dipasang** |

## Data

Lihat [`data/LICENSES.md`](../data/LICENSES.md) (OSM ODbL; DEM belum diverifikasi).

## Image Docker

| Image | Tag | Isi & lisensi |
|---|---|---|
| `postgis/postgis` | `18-3.7` | PostgreSQL 18 (PostgreSQL License) + PostGIS 3.7 (GPL-2.0-or-later); dipakai sebagai layanan terpisah, tidak ditautkan ke kode GFC |

## Alat pengembangan (tidak ikut runtime)

Lisensi dicek dari metadata crate (`cargo info`) dan API GitHub per 2026-12-09.

| Alat | Lisensi |
|---|---|
| Rust toolchain (rustc, cargo, rustfmt, clippy) | MIT OR Apache-2.0 |
| just 1.59.0 | CC0-1.0 |
| uv | MIT OR Apache-2.0 |
| gitleaks 8.30.1 | MIT |
| cargo-audit, cargo-deny, cargo-fuzz, cargo-ndk | MIT OR Apache-2.0 (masing-masing) |
| GitHub Actions: actions/checkout, actions/upload-artifact, dtolnay/rust-toolchain, astral-sh/setup-uv | MIT (CI saja) |
| GitHub Action: taiki-e/install-action | Apache-2.0 (CI saja) |
| GitHub Action: Swatinem/rust-cache | LGPL-3.0 (CI saja; tidak didistribusikan bersama karya) |
| ZXing core + `com.journeyapps:zxing-android-embedded` 4.3.0 | Apache-2.0 (pemindai QR aktivasi di aplikasi Android) |
| Pillow (hanya untuk `docs/brand/render_png.py` membuat ulang PNG/ICO merek) | MIT-CMU |
| Aset merek GeoForceCare (`docs/brand/`, ikon web/Android) | karya proyek sendiri; wordmark memakai tumpukan fon `Plus Jakarta Sans`/`Inter`/sistem dan belum dikunci ke satu fon berlisensi |

## API eksternal

| API | Versi | Sumber | Ketentuan |
|---|---|---|---|
| MAGMA Open API (PVMBG, Badan Geologi) | v2 | Dokumentasi resmi <https://documenter.getpostman.com/view/8106830/2sBY4Mu1rW>; base URL `https://vsi.esdm.go.id/data` | Sumber data wajib lomba (PK §2.2); dipakai sesuai KTK §2–§5 dan §8; tidak memberi hak kepemilikan atas API/data (PK §9.9); kredensial tim berlaku s.d. 14 Des 2026 07.00 WIB. Rincian: [`docs/adr/0003-api-magma.md`](adr/0003-api-magma.md) |

## Layanan proprietary

Tidak ada yang dipakai. Peta memakai tile PMTiles self-host dari OSM; tidak ada layanan notifikasi,
LLM cloud, atau tunnel proprietary. Penggunaan apa pun di masa depan wajib izin tertulis panitia dan
dicatat di sini + ADR.
