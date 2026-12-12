# Kepatuhan terhadap peraturan MAGMA API Hack 2026

Tabel ini memetakan setiap aturan ke bukti di repo. Sumber resmi:
[`docs/rules/Peraturan_MAGMA_API_Hack_2026.pdf`](rules/Peraturan_MAGMA_API_Hack_2026.pdf); nomor pasal
diverifikasi terhadap PDF pada 2026-12-10. Singkatan: **PK** = *Peraturan dan Ketentuan* (hal. 1–5),
**KTK** = lampiran *Ketentuan Teknis dan Keamanan* (hal. 6–9), **Dok API** = dokumentasi API resmi
(fakta di [`docs/adr/0003-api-magma.md`](adr/0003-api-magma.md)), **Email** = email panitia 10 Des 2026.
Baris berpasal "Kebijakan tim" berasal dari CLAUDE.md dan lebih ketat dari peraturan.
Bila ada konflik, peraturan resmi yang menang.

Status: ✅ terpenuhi & ada buktinya · ⏳ direncanakan/sebagian · ❌ belum.
Diperbarui setiap fitur yang menyentuh aturan lomba (Definition of Done, CLAUDE.md §16).

## A. Penggunaan API MAGMA

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| A1 | Panggilan API MAGMA hanya dari backend; Secret Key/token tidak ada di kode sumber, frontend, Android, log, atau repo, dan disimpan sebagai *environment variable* | KTK §2.4–2.6 | `MagmaClient` (`crates/gfc-magma/src/client.rs`) satu-satunya jalur ke MAGMA; `gfc-ffi` (Android) tidak bergantung padanya (`docs/ARCHITECTURE.md` §4); kredensial dibaca dari env dan disensor dari `Debug` serta pesan galat (test `valid_config_loads_and_debug_redacts_credentials`, `failed_login_transport_never_leaks_credentials`); `.env` di-ignore; gitleaks | ✅ klien / ⏳ integrasi web |
| A2 | Token *bearer* dari login App ID + Secret Key dikirim di header `Authorization` pada setiap permintaan; token disimpan aman dan dipakai ulang | KTK §2.2–2.3; Dok API (Login) | `MagmaClient::ensure_token` memakai ulang token tersimpan; `bearer_auth` pada setiap `/api/v2`; state token 0600 di folder 0700, ditulis atomik (`token.rs`, test `save_and_load_round_trip_with_private_permissions`) | ✅ |
| A3 | Login maksimal 1×/jam per kredensial (Dok API: login gagal maks. 10×/jam); guard di kode | KTK §3.2; Dok API (Login) | `TokenState::check_login_allowed`: login ditolak < 3600 s sejak login sukses dan setelah 3 login gagal per jam; tanpa retry otomatis (test `guard_refuses_second_login_within_an_hour`, `guard_stops_after_failed_logins_and_forgets_old_ones`) | ✅ |
| A4 | Kuota per App ID sesuai dokumentasi: 60 permintaan/menit dan 5.000/hari untuk `/api/v2`; permintaan lewat batas ditolak (429 + `Retry-After`); dilarang memakai > 1 pasang kredensial atau mengakali batas | KTK §3.1, 3.3, 3.5; Dok API (Geohazard API) | Jeda minimum antar-request ≥ 1 s (≤ 60/menit) di `MagmaClient`. `MagmaHub`: jadwal ADR-0004 = 1.684 permintaan `/api/v2`/hari (test `scheduled_quota_use_is_1684_requests_per_day`) + permintaan sesuai kebutuhan maks. 60/jam (test `the_on_demand_budget_caps_fetches_per_hour`), sehingga jadwal + permintaan pengguna ≤ 3.124/hari (< 5.000), ditambah 1 permintaan VEN per letusan baru; 429 menjeda semua `/api/v2` sesuai `Retry-After` tanpa retry (test `rate_limit_pauses_every_token_request_for_retry_after`) | ✅ adapter |
| A5 | Wajib cache; dilarang polling dengan interval < 3 detik | KTK §3.4 | `MAGMA_CACHE_TTL_SECS=60` di `.env.example`; konstanta `MIN_CACHE_TTL_SECS = 3`; `HubConfig::validate` menolak TTL < 3 s dan `schedule::validate` menolak interval polling < 3 s (test `polling_faster_than_3_s_is_refused`, `config_reads_the_environment_and_enforces_limits`); cache *single-flight* di `MagmaHub` (test `concurrent_requests_share_one_fetch_until_the_ttl`) | ✅ adapter / ⏳ integrasi web |
| A6 | Hanya endpoint yang tercantum di dokumentasi resmi; tidak menebak URL | KTK §5.1 | `MAGMA_BASE_URL` dari contoh URL dokumentasi resmi (ADR-0003 kep. 1); daftar putih `endpoints::DOCUMENTED` (43 endpoint) — path lain ditolak sebelum request terkirim (test `undocumented_or_tricky_paths_are_refused`, `undocumented_path_is_refused_before_sending`) | ✅ |
| A7 | Dilarang scanning, fuzzing, brute force, uji penetrasi, mengakali autentikasi/pembatasan, atau DoS terhadap API MAGMA/sistem PVMBG; dilarang membebani layanan secara tidak wajar | KTK §5.2–5.4; PK §10.1–10.2 | `just fuzz` hanya menarget decoder milik sendiri (`crates/gfc-protocol/fuzz`); `docs/SECURITY.md` §4 | ✅ |
| A8 | Kredensial hanya untuk anggota tim dan tidak disebarkan; bila terbuka/hilang segera lapor panitia (dicabut, diganti 1×; terbuka kedua kali = pelanggaran) | PK §4.4, §10.3; KTK §2.4, 2.7–2.9; Email | `.env` lokal (0600) di-ignore Git; `~/` dan `magma_token.json` di `.gitignore` sebagai jaring pengaman; URL login (memuat Secret Key) tidak pernah di-log (ADR-0003 kep. 4); aturan pemakaian bersama dan pelaporan di `docs/SECURITY.md` §5.1 | ✅ |
| A9 | Kredensial dan token dinonaktifkan setelah masa pengembangan (14 Des 2026 07.00 WIB), kecuali tim finalis sampai penilaian akhir | KTK §2.10; Email; Dok API (Login) | Video demo dengan data LIVE direkam sebelum batas itu; setelahnya UI menampilkan cache terakhir berlabel "mungkin tidak terkini" (ADR-0003 kep. 6). `gfc-magma`: begitu token kedaluwarsa, hub berhenti meminta `/api/v2` tanpa login ulang; jawaban terakhir disimpan di `MAGMA_CACHE_DIR` (di luar repo) dan dimuat lagi saat restart, lalu tampil berlabel "mungkin tidak terkini" (test `the_last_answers_survive_a_restart`, `on_demand_answers_survive_a_restart`) | ✅ cache / ⏳ video Hari 4 |
| A10 | Kerentanan di API MAGMA/sistem PVMBG yang tidak sengaja ditemukan dilaporkan tertutup ke panitia paling lambat 1×24 jam, tidak dimanfaatkan atau disebarkan | KTK §6.1–6.3 | Prosedur tim di `docs/SECURITY.md` §6; tidak ada pengujian keamanan terhadap MAGMA (A7) | ✅ prosedur |

## B. Penyajian informasi kebencanaan

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| B1 | Dilarang mengubah, menafsirkan ulang, atau memprakirakan status/tingkat aktivitas gunung api lalu menyajikannya sebagai status resmi; dilarang menyajikan informasi menyesatkan atau mengubah data sumber | KTK §8.3; PK §10.6 | Tidak ada model gunung: `ml/` hanya memodelkan manusia (`ml/src/gfc_ml/__init__.py`); `proto/gfc/v1/ml.proto` tanpa RPC gunung; data MAGMA masuk model hanya sebagai waktu kejadian, geometri resmi, dan jendela peringatan (ADR-0004 bagian 4); bagian `gempa`/`visual`/`klimatologi` VAR tidak diurai sama sekali (test `var_drops_the_sections_that_must_not_feed_models`); teks resmi verbatim di `SignedAlert` (`crates/gfc-trust`) | ✅ desain / ⏳ alert |
| B2 | Status/tingkat aktivitas yang tampil wajib sesuai sumber resmi MAGMA; panitia mencocokkan aplikasi finalis, dan yang tidak sesuai dinyatakan tidak memenuhi syarat penilaian | KTK §8.2, §8.6 | `GET /api/v1/gfc/live/volcanoes` menyajikan `SignedAlert` tersimpan (teks `level_text`/`recommendation_text` verbatim) dan mengembalikan `503` "data MAGMA belum tersedia" bila kosong — tidak mengarang data (test `live_feed_reports_no_data_...`); worker MAGMA di luar scope | ⏳ (endpoint siap; integrasi MAGMA/UI menyusul) |
| B3 | Setiap tampilan memuat sumber "MAGMA Indonesia, PVMBG", waktu informasi diterbitkan atau terakhir diperbarui, dan keterangan bahwa aplikasi bukan kanal peringatan resmi PVMBG (kebijakan tim menambah waktu diambil/diterima) | KTK §8.1 | Konstanta `SOURCE_ATTRIBUTION` dan `DISCLAIMER` + test di `gfc-magma`; setiap getter `MagmaHub` mengembalikan `Attributed<T>` (sumber, penyangkalan, waktu terbit verbatim, waktu diambil; test `live_values_name_magma_and_carry_the_disclaimer`, `getters_carry_attribution_and_the_hub_mode`); penyangkalan di `README.md` | ✅ adapter / ⏳ UI |
| B4 | Data cache wajib disertai waktu pembaruan dan tidak ditampilkan sebagai data terkini bila kedaluwarsa | KTK §8.4 | `MAGMA_STALE_AFTER_SECS` di `.env.example`; flag `stale` + `stale_label` ("mungkin tidak terkini") di `Attributed<T>` dihitung dari umur data (test `values_turn_stale_at_the_limit`, `old_data_is_flagged_stale`); data terjadwal basi setelah maks(`MAGMA_STALE_AFTER_SECS`, 2× interval polling); salinan cache tetap disajikan dengan waktu diambilnya bila MAGMA gagal (test `a_cached_copy_is_served_when_the_upstream_fails`), juga setelah restart lewat `MAGMA_CACHE_DIR` dengan waktu diambil aslinya (test `the_last_answers_survive_a_restart`) | ✅ adapter / ⏳ UI |
| B5 | Tidak memakai logo PVMBG, Badan Geologi, atau Kementerian ESDM yang memberi kesan layanan resmi | KTK §8.5 | Tidak ada aset logo di aplikasi (PDF peraturan di `docs/rules/` hanya rujukan, bukan bagian UI) | ✅ |
| B6 | Tidak mengeluarkan instruksi evakuasi; titik kumpul hanya dari sumber resmi berlabel | Kebijakan tim (CLAUDE.md §2.2), turunan PK §10.6 | Desain UI Posko/Live (`docs/ARCHITECTURE.md`) | ⏳ |
| B7 | Mode LIVE vs SIMULASI dipisah total | Kebijakan tim (CLAUDE.md §10.2), turunan KTK §8.2–8.3 | `scenarios/marapi-2023/scenario.toml` (`mode = "SIMULASI"`); `gfc-magma`: mode melekat pada sumber (`MagmaClient` = LIVE, `FixtureSource` = SIMULASI), satu hub satu mode, dan setiap `Attributed`/`HubEvent` membawa `mode`; sumber SIMULASI tidak pernah berlabel MAGMA (test `simulation_values_never_name_magma_as_source`); cache disk terpisah per mode (`<MAGMA_CACHE_DIR>/LIVE`, `/SIMULASI`) dan berkas bermode lain ditolak saat dimuat (test `modes_never_share_answers`); kolom `mode` di migrasi `apps/web/database/migrations/*_expand_gfc_schema.rs`; repository memfilter per `mode`; test integrasi `apps/web/tests/api.rs` (`headcount` SIMULASI vs LIVE, default SIMULASI, feed `signed_alerts` per mode) | ✅ adapter / ✅ web |
| B8 | Overlay pemodelan `volcano_advisory` (Geospatial API) tidak pernah disajikan sebagai level KRB; `remark`-nya ditampilkan apa adanya | Dok API (Geohazard Location Awareness); KTK §8.3 | ADR-0003 kep. 7 | ⏳ bila dipakai |

## C. Komponen & keamanan

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| C1 | Komponen runtime (library, framework, SDK, layanan, basis data, dataset) open source berlisensi jelas; layanan *runtime* proprietary hanya bila ada alternatif open source pengganti atau izin tertulis panitia | KTK §10.1–10.6 | `docs/THIRD_PARTY.md`; `deny.toml` (`cargo deny check licenses`); peta self-host PMTiles (bukan layanan proprietary) | ✅ awal |
| C2 | HTTPS untuk aplikasi yang didemokan secara daring | KTK §7.1 | `APP_URL=https://…` di `.env.example`; `deploy/Caddyfile` (templat) | ⏳ Hari 4 |
| C3 | Validasi semua masukan pengguna dan unggahan (jenis & ukuran); tidak ada fungsi unggah/admin tanpa autentikasi | KTK §7.1 | Parser `gfc-protocol` memvalidasi panjang & rentang (`ObservationRecord::parse`, `BeaconFields::new`); route admin (`alerts/issue`, `revocations/publish`) wajib `Authorization: Bearer <GFC_ADMIN_TOKEN>` (401/403, test `admin_routes_require_a_token_...`); ingest bundel diverifikasi terhadap anchor kepercayaan **server** + sertifikat perangkat di DB (403 untuk perangkat belum aktivasi/tercabut); `LimitBody::bytes(256*1024)` pada `/v1/gfc/bundles`; sync butuh tanda tangan perangkat (401 tanpa header) — semua diuji di `apps/web/tests/api.rs` | ✅ API |
| C4 | Tidak ada Secret Key, token, kata sandi, atau kredensial lain di kode sumber dan riwayat Git | KTK §7.1, §2.5 | `.gitleaks.toml`; `just check-secrets`; CI menjalankan gitleaks pada seluruh riwayat (`.github/workflows/ci.yml`); pemindaian 2026-12-09 (gitleaks 8.30.1): riwayat + working tree tanpa temuan | ✅ (ulangi sebelum penyerahan) |
| C5 | Menyertakan berkas contoh konfigurasi `.env.example` | KTK §7.1 | `.env.example` (tanpa nilai kredensial) | ✅ |
| C6 | Lampiran pemindaian kerentanan dependensi (mis. `npm audit`, `pip-audit`, OWASP Dependency-Check) + daftar komponen (nama, versi, sumber, lisensi) | KTK §7.2, §10.7; PK §6.5 | `just audit` → `docs/audits/`; `docs/THIRD_PARTY.md` | ⏳ audit Hari 4 |
| C7 | Pengungkapan asisten AI beserta kegunaannya; tim bertanggung jawab penuh; finalis mampu menjelaskan setiap bagian kode | KTK §9 | `docs/AI_ASSISTANTS.md` | ✅ (tinjauan tim ⏳) |
| C8 | Panitia memeriksa keamanan kode finalis; temuan kritis wajib diperbaiki; keamanan berbobot 7% dari aspek Fungsionalitas & kualitas teknis (20%) | KTK §7.3–7.5 | `just check`, `just audit`; `docs/SECURITY.md` | ⏳ Hari 4 |

## D. Hak kekayaan intelektual

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| D1 | Hak ekonomi atas karya beralih ke PVMBG (lewat surat pernyataan yang ditandatangani tim); hak moral tetap pada pencipta; lisensi repo menunggu klarifikasi | PK §9.1–9.4 | Tidak ada file `LICENSE`; keputusan dicatat di `docs/adr/` setelah klarifikasi | ⏳ klarifikasi |
| D2 | Komponen pihak ketiga tetap tunduk pada lisensinya dan wajib diungkapkan; tidak memasukkan kode/desain/materi pihak lain tanpa izin atau lisensi sah | PK §9.5–9.8 | `docs/THIRD_PARTY.md`; `deny.toml` | ✅ awal |

## E. Pengumpulan & jadwal

| # | Aturan | Pasal | Bukti di repo | Status |
|---|---|---|---|---|
| E1 | Aplikasi wajib memanfaatkan API MAGMA sebagai salah satu sumber data atau komponen utama | PK §2.2 | `crates/gfc-magma` + halaman Live (`apps/web`) | ⏳ Hari 1–3 |
| E2 | Pengembangan 10–13 Des 2026; hasil dikumpulkan sebelum 14 Des 2026 (jam pasti belum dikonfirmasi) | PK §5.2, §5.4 | Rencana sprint CLAUDE.md §16; pertanyaan terbuka no. 5 (`docs/adr/README.md`) | ⏳ |
| E3 | Yang dikumpulkan: kode sumber, aplikasi yang bisa dijalankan/didemokan, dokumentasi singkat (nama & deskripsi, masalah, fitur & cara kerja, pemanfaatan API MAGMA, teknologi, instalasi, tautan repo), video demo, daftar komponen | PK §6.1–6.5 | `README.md` (semua butir dokumentasi); `docs/THIRD_PARTY.md`; video demo belum ada | ⏳ Hari 4 |
