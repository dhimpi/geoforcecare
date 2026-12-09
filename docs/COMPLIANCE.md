# Kepatuhan terhadap peraturan MAGMA API Hack 2026

Tabel ini memetakan setiap aturan ke bukti di repo. Sumber resmi:
`docs/rules/Peraturan_MAGMA_API_Hack_2026.pdf` (**belum ada di repo** — lihat `docs/rules/README.md`).
Nomor Bab yang ditulis di sini hanya yang dikutip CLAUDE.md; sisanya ditandai **verifikasi di PDF**.
Bila ada konflik, peraturan resmi yang menang.

Status: ✅ terpenuhi & ada buktinya · ⏳ direncanakan/sebagian · ❌ belum.
Diperbarui setiap fitur yang menyentuh aturan lomba (Definition of Done, CLAUDE.md §16).

## A. Penggunaan API MAGMA

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| A1 | Panggilan API MAGMA hanya dari backend; Secret Key/token tidak ada di frontend, Android, log, atau repo | verifikasi di PDF | Hanya crate backend `crates/gfc-magma` yang boleh memanggil MAGMA; `gfc-ffi` (Android) tidak bergantung padanya (`docs/ARCHITECTURE.md` §4); `.env.example` tanpa nilai; gitleaks | ⏳ adapter Hari 1 |
| A2 | Login maksimal 1 kali per jam; token disimpan di server dan dipakai ulang; guard di kode | verifikasi di PDF | `crates/gfc-magma` — guard `last_login_at` + test (CLAUDE.md §6.5) | ⏳ Hari 1 |
| A3 | Wajib caching; interval polling minimal 3 detik | verifikasi di PDF | `MAGMA_CACHE_TTL_SECS=60` di `.env.example`; cache single-flight TTL ≥ 3 s di `gfc-magma` | ⏳ Hari 1 |
| A4 | Hanya endpoint dari dokumentasi resmi; tidak menebak URL | verifikasi di PDF | `MAGMA_BASE_URL` kosong di `.env.example` (URL tebakan di versi lama dihapus); `FixtureSource` berlabel SIMULASI sampai dokumentasi diterima | ✅ / ⏳ |
| A5 | Dilarang fuzzing, scanning, load test, uji penetrasi terhadap MAGMA/PVMBG | verifikasi di PDF | `just fuzz` hanya menarget decoder milik sendiri (`crates/gfc-protocol/fuzz`); `docs/SECURITY.md` §4 | ✅ |

## B. Penyajian informasi kebencanaan

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| B1 | Dilarang mengubah, menafsirkan ulang, atau memprakirakan status/tingkat aktivitas gunung api | Bab 8.3 | Tidak ada model gunung: `ml/` hanya memodelkan manusia (`ml/src/gfc_ml/__init__.py`); `proto/gfc/v1/ml.proto` tanpa RPC gunung; teks resmi verbatim di `SignedAlert` (`crates/gfc-trust`) | ✅ desain / ⏳ alert |
| B2 | Status yang tampil harus cocok dengan data MAGMA | Bab 8.6 | Halaman Live menampilkan data MAGMA apa adanya (`apps/web`) + test byte-for-byte | ⏳ Hari 3 |
| B3 | Setiap tampilan data MAGMA memuat sumber "MAGMA Indonesia, PVMBG", waktu terbit, waktu diambil/diterima, penyangkalan "Bukan kanal peringatan resmi PVMBG" | verifikasi di PDF | `Attributed<T>` di `gfc-magma`; penyangkalan di `README.md` | ⏳ |
| B4 | Data cache lama ditandai "mungkin tidak terkini" | verifikasi di PDF | `MAGMA_STALE_AFTER_SECS` di `.env.example`; flag `stale` di `Attributed<T>` | ⏳ |
| B5 | Tidak memakai logo/identitas PVMBG/Badan Geologi yang menimbulkan kesan resmi | verifikasi di PDF | Tidak ada aset logo di repo | ✅ |
| B6 | Tidak mengeluarkan instruksi evakuasi; titik kumpul hanya dari sumber resmi berlabel | verifikasi di PDF | Desain UI Posko/Live (`docs/ARCHITECTURE.md`) | ⏳ |
| B7 | Mode LIVE vs SIMULASI dipisah total | verifikasi di PDF | `scenarios/marapi-2023/scenario.toml` (`mode = "SIMULASI"`); kolom `mode` di skema DB + test pemisahan query | ⏳ Hari 1–3 |

## C. Komponen & keamanan

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| C1 | Komponen runtime open source berlisensi jelas; layanan proprietary butuh izin tertulis panitia | Bab 10.5–10.6 | `docs/THIRD_PARTY.md`; `deny.toml` (`cargo deny check licenses`); peta self-host PMTiles (bukan layanan proprietary) | ✅ awal |
| C2 | HTTPS wajib | verifikasi di PDF | `APP_URL=https://…` di `.env.example`; `deploy/Caddyfile` (templat) | ⏳ Hari 4 |
| C3 | Validasi semua input; tidak ada fungsi admin/unggah tanpa autentikasi | verifikasi di PDF | Parser `gfc-protocol` memvalidasi panjang & rentang (`ObservationRecord::parse`, `BeaconFields::new`); route API bertanda tangan (`docs/ARCHITECTURE.md`) | ⏳ |
| C4 | Tidak ada kredensial di riwayat Git | verifikasi di PDF | `.gitleaks.toml`; `just check-secrets`; CI menjalankan gitleaks pada seluruh riwayat (`.github/workflows/ci.yml`); pemindaian 2026-12-09 (gitleaks 8.30.1): riwayat + working tree tanpa temuan | ✅ (ulangi sebelum penyerahan) |
| C5 | Wajib `.env.example` | verifikasi di PDF | `.env.example` (placeholder saja) | ✅ |
| C6 | Lampiran audit dependensi + daftar komponen & lisensi | verifikasi di PDF | `just audit` → `docs/audits/`; `docs/THIRD_PARTY.md` | ⏳ audit Hari 4 |
| C7 | Pengungkapan penggunaan asisten AI; finalis bisa menjelaskan setiap baris | verifikasi di PDF | `docs/AI_ASSISTANTS.md` | ✅ (tinjauan tim ⏳) |

## D. Hak kekayaan intelektual

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| D1 | Hak ekonomi atas karya beralih ke PVMBG; lisensi repo menunggu klarifikasi | Bab 9 | Tidak ada file `LICENSE`; keputusan dicatat di `docs/adr/` setelah briefing | ⏳ briefing |
