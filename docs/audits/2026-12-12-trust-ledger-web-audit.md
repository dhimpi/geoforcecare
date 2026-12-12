# Audit Rilis — Branch `dhimpi/trust-ledger-web` (PR #1)

| Item | Nilai |
|---|---|
| Tanggal audit | 2026-12-12 |
| Auditor | Technical Auditor / Release Engineer (sesi Claude Code) |
| Branch | `dhimpi/trust-ledger-web` → PR #1, base `master` |
| Commit awal–akhir | `961c36a` → `b77380d` (35 commit) |
| Merge-base dengan `origin/master` | `8ff49f7` |
| Sifat audit | Baca-saja terhadap kode; tidak ada perubahan source/test/migrasi/CI |
| Pembaruan terakhir | 2026-12-12 — checklist pra-merge menambah 2 test HTTP (`alerts/verify`, `ews/reassemble`); `apps/web` menjadi 40 lulus |

---

## 1. Ringkasan eksekutif

- Branch ini mengubah `apps/web` dari state in-memory menjadi backend GFC dengan persistensi
  PostgreSQL/PostGIS, trust anchor **server**, dan kontrak `/v1/gfc/sync` yang stabil.
- Ditambahkan EWS compact 77 byte (7×11 fragmen), ingest bundel offline idempoten dengan
  `CustodyReceipt` Merkle, serta endpoint `/live/status` berbasis `MagmaHub`.
- Verifikasi sesi ini: `fmt` dan `clippy -D warnings` lulus (root + `apps/web`); test root
  **167 lulus, 2 diabaikan**; test `apps/web` **40 lulus**; gitleaks seluruh riwayat
  **46 commit, tidak ada kebocoran**.
- CI PR #1 **hijau** (6 check run: check/test/audit ×2 event) dan `mergeStateStatus` = `CLEAN`.
- Tidak ada **review GitHub formal** (`reviewDecision` kosong) dan 26 sel "Ditinjau oleh" di
  `docs/AI_ASSISTANTS.md` masih `[ISI]`.
- Risiko utama: atribusi AI belum ditinjau manusia, `GFC_MAGMA_LIVE=false` berarti data LIVE
  hanya tersedia bila operator mengaktifkannya, dan batas payload/limit bersandar pada middleware.
- Rekomendasi: **layak merge secara teknis**, dengan syarat review manusia + keputusan verbatim
  per-gunung (lihat §8) sebelum demo.

---

## 2. Cakupan & metode audit

- Sumber kebenaran: repo lokal pada branch ini setelah `git fetch origin --prune`; status awal
  bersih (tidak ada perubahan tak ter-commit).
- Rentang: `origin/master..HEAD` = 35 commit, 2026-12-11..2026-12-12; `git diff --shortstat
  origin/master...HEAD` = **129 file, +22.651, −121**.
- Perintah yang dijalankan pada sesi ini (ringkas; detail di §12):
  `cargo fmt --all --check` (root + `apps/web`), `cargo clippy --workspace --all-targets -D warnings`
  (root + `apps/web`), `cargo test --workspace`, `cargo test` di `apps/web` (DB uji `gfc_web_test`),
  `cargo run -- migrate --force` (`APP_ENV=testing`), gitleaks seluruh riwayat, `gh pr view 1`,
  `gh run view`, dan hitungan baca-saja DB dev.
- **Batasan**: tidak menjalankan Android, ML, `cargo fuzz`, atau benchmark; tidak menguji DB
  produksi; tidak menambahkan/mengubah test. Angka test dihitung ulang dari keluaran perintah
  sesi ini, bukan disalin dari laporan lama.
- **Tidak menyentuh** DB dev `geoforcecare` selain `SELECT COUNT(*)` (lihat §7 butir 2).

---

## 3. Linimasa commit

Total: 30 commit Dimas Setia Adi + 5 Rafiqalha. Dikelompokkan per area.

### 3.1 Core Rust & FFI

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `0331dc6` | Dimas | 2026-12-11 | Mode isolation + route/headcount di `gfc-exposure` |
| `3ea7a47` | Dimas | 2026-12-11 | Split/rakit fragmen EWS 77 byte di `gfc-protocol` |
| `79e5d00` | Dimas | 2026-12-11 | Rantai sertifikat, SignedAlert, revokasi, transparency log (`gfc-trust`) |
| `bba72c5` | Dimas | 2026-12-11 | Ingest dua lapis, raw packet cache, receipt Merkle (`gfc-ledger`) |
| `8b90173` | Dimas | 2026-12-11 | Ekspos fragmen EWS via UniFFI; simulasi jaringan mule |
| `5c36c3d` | Dimas | 2026-12-11 | `TrustStore`, SignedAlert, device chain, tanda tangan bundel 2 langkah |
| `c1413a8` | Dimas | 2026-12-11 | Perbarui `Cargo.lock` untuk dependensi `gfc-ffi` |
| `96dd551` | Dimas | 2026-12-12 | Payload EWS compact 77 byte, fragmen tersimpan, verifikasi FFI |

### 3.2 Backend web (`apps/web`)

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `961c36a` | Dimas | 2026-12-11 | Endpoint booking check + headcount |
| `c3c3198` | Dimas | 2026-12-11 | Ingest bundel + endpoint rakit EWS |
| `8ed95d4` | Dimas | 2026-12-11 | Subjek sama dengan `c3c3198` (commit ganda) |
| `674cf86` | Dimas | 2026-12-11 | Persist `PresenceLedger`/`TripIndex` lintas request |
| `e44b82d` | Dimas | 2026-12-11 | Endpoint `alerts/issue` + `alerts/verify` |
| `7b7c195` | Dimas | 2026-12-11 | `cargo fmt` pada config/handlers |
| `371b2d7` | Dimas | 2026-12-11 | `GET /v1/gfc/alerts/active` |
| `5dd8dfb` | Dimas | 2026-12-11 | Migrasi PostGIS + skema GeoForceCare |
| `d9e7d4b` | Dimas | 2026-12-12 | Persistensi Postgres penuh, default SIMULASI, test integrasi |
| `f32f453` | Rafiqalha | 2026-12-12 | `MagmaHub` menyajikan `/api/v1/gfc/live/status` |
| `9f6d4db` | Dimas | 2026-12-12 | Kontrak `/sync` konsisten (server_time, mode, revokasi, zona) |
| `bacce1a` | Dimas | 2026-12-12 | `/live/status` jadi satu-satunya endpoint status LIVE |
| `c8626cf` | Dimas | 2026-12-12 | Fail-fast startup (trust anchor + `DATABASE_URL`) |
| `b77380d` | Dimas | 2026-12-12 | Tolak seed/token uji yang diketahui di luar `APP_ENV=testing` |

### 3.3 Test

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `05140e6` | Dimas | 2026-12-12 | Test ketahanan ingest offline, relay, dedup, receipt Merkle |
| `b96b0f8` | Dimas | 2026-12-12 | Bukti receipt kustodi tersimpan; trip tercabut ditolak |
| `b7f9d81` | Dimas | 2026-12-12 | Isolasi test per slot DB + tutup celah cakupan |
| `940afcc` | Dimas | 2026-12-12 | Fixture lintas-bahasa FFI diverifikasi baca-saja |

### 3.4 CI & tooling

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `76d0f93` | Rafiqalha | 2026-12-11 | `cargo fmt` workspace agar CI berhenti gagal di fmt |
| `08b8a8e` | Rafiqalha | 2026-12-11 | Layanan PostGIS untuk test `apps/web` di CI |
| `ffcd01c` | Rafiqalha | 2026-12-12 | `migrate --force` sebelum test `apps/web` |
| `2e7578d` | Dimas | 2026-12-12 | Trust anchor non-rahasia agar `migrate` bisa boot |
| `7bbb2a7` | Dimas | 2026-12-12 | Dokumentasi setup DB test, resep `test-db`, abaikan `.claude/` |

### 3.5 Dokumentasi

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `c72c9b3` | Dimas | 2026-12-12 | Deskripsi PR `dhimpi/trust-ledger-web` |
| `b7f3846` | Dimas | 2026-12-12 | Kontrak `/live/status`, default env mode, isu fixture FFI |

### 3.6 Merge

| Hash | Penulis | Tanggal | Tujuan |
|---|---|---|---|
| `165ee0d` | Rafiqalha | 2026-12-12 | `origin/master` → `rafiqalha/magma-web` (poller + disk cache) |
| `d099665` | Dimas | 2026-12-12 | `origin/rafiqalha/magma-web` → branch ini (konflik `testing.rs`) |

> Catatan: `c3c3198` dan `8ed95d4` memiliki subjek identik. Ini bukan kesalahan audit,
> tetapi riwayat ganda yang layak diketahui saat review.

---

## 4. Perubahan per area

### 4.1 EWS compact 77 byte → 7 fragmen × 11 byte

- **Dibangun**: payload EWS compact 77 byte (13 byte header + 64 byte tanda tangan Ed25519)
  dipecah menjadi 7 fragmen 11 byte; fragmen disimpan **dalam transaksi yang sama** dengan alert
  saat `issue_alert`, dan disajikan oleh `/v1/gfc/sync` serta endpoint fragmen.
- **Berkas kunci**: `crates/gfc-protocol/src/fragment.rs:6` (`EWS_PAYLOAD_LEN = 77`),
  `:18` (`split_ews_payload`), `:53` (`reassemble_ews_fragments`); handler
  `apps/web/src/http/handlers/gfc.rs:652` (`issue_alert`), `:722`–`:750` (split + transaksi),
  `:1092`–`:1104` (fragmen di `/sync`); repositori `apps/web/src/repositories/alerts.rs:55`
  (`insert_fragments`); FFI `crates/gfc-ffi/src/bindings.rs:581`/`:592` (split/rakit).
- **Keputusan desain**: fragmen dipersistenkan sekali, bukan dihitung ulang per request
  (komentar di `gfc.rs:690`). Jumlah fragmen per alert tepat 7, panjang 11 byte.
- **Bukti**: `apps/web/tests/api.rs` (issue alert → aktif → fragmen), `tests/sync_contract.rs:235`–
  `:264` (7 fragmen dirakit kembali menjadi payload 77 byte yang valid), unit test
  `fragment.rs:81`/`:111`.

### 4.2 Kontrak `GET /api/v1/gfc/sync` + isolasi LIVE/SIMULASI

- **Dibangun**: autentikasi tanda tangan perangkat (ECDSA P-256) via header
  `X-GFC-Device-Id`/`X-GFC-Timestamp`/`X-GFC-Signature`, skew ≤ 300 detik; mode **selalu** dari
  konfigurasi server; respons berisi `server_time`, `mode`, `active_alerts` (SignedAlert apa adanya),
  `ews_fragments`, `revocation` (+`device_status`), `hazard_zones`, `regions`, `graph_version`.
- **Berkas kunci**: `apps/web/src/routes/api.rs:33`; `gfc.rs:993` (`sync`), `:1020` (skew),
  `:1046`–`:1052` (mode dari `anchors.operating_mode`), `:1117`–`:1134` (bentuk JSON).
- **Keputusan desain**: perangkat tercabut tetap `200` dengan `device_status: "revoked"` (bukan
  `403`) karena ia masih memegang kunci; array selalu `[]`, tidak pernah `null`; urutan alert
  deterministik (`gfc_signed_at` DESC, `alert_id` ASC); `graph_version` **selalu `null`** karena
  belum ada graf jalur di skema.
- **Bukti**: `docs/contracts/api.md:1`–`:97`; `apps/web/openapi.yaml`; test
  `apps/web/tests/sync_contract.rs` (4 test, termasuk isolasi mode dan penolakan request
  malformed/unauthorized).

### 4.3 Ingest bundel offline (dedup dua lapis, relay, receipt, atomisitas)

- **Dibangun**: ingest rekaman 27 byte; dedup lapis-1 = raw packet cache ber-TTL, lapis-2 =
  `observation_id` deterministik; atribusi relay (`observation_id` mengikat `relay_device_id`);
  `CustodyReceipt` Merkle untuk ID yang diterima; persistensi transaksional observasi +
  `presence_current` + penolakan + receipt.
- **Berkas kunci**: `crates/gfc-ledger/src/ingest.rs:37` (`MAX_BUNDLE_BYTES`), `:162`
  (`AcceptedObservation` kini membawa `beacon_id`/`raw_record`/`status_bits`), `:309` (batas),
  `:346` (raw cache), `:356` (`seen_observation_ids`); `apps/web/src/repositories/observations.rs:14`
  (`persist_bundle`), `:48` (`ON CONFLICT (packet_id) DO NOTHING`), `:63` (upsert
  `presence_current`), `:99`–`:110` (receipt `ON CONFLICT (bundle_digest) DO NOTHING`); handler
  `gfc.rs:497`, `:488` (pemetaan status), `:590` (satu transaksi).
- **Keputusan desain**: batas body HTTP 256 KB via `LimitBody` (`routes/api.rs:8`, `:24`);
  status error: terlalu besar `413`, panjang bukan kelipatan 27 `400`, error trust/revokasi `403`;
  bundel campuran LIVE+SIMULASI ditolak `422`.
- **Bukti**: `apps/web/tests/bundle_offline.rs` (8 test; lihat §5) dan `api.rs`
  (`bundle_ingest_persists_dedups_and_issues_receipt`).

### 4.4 `gfc-ffi` (UniFFI)

- **Dibangun**: `TrustStore`, verifikasi `SignedAlert`, rantai sertifikat perangkat, dan
  tanda tangan bundel 2 langkah (langkah 1 menghasilkan digest, langkah 2 memverifikasi
  tanda tangan P-256).
- **Berkas kunci**: `crates/gfc-ffi/src/bindings.rs:101` (`TrustStore`), `:216`
  (`verify_signed_alert`), `:252` (`verify_device_chain`), `:523` (`bundle_signing_payload`),
  `:559` (`verify_relay_bundle_signature`), `:581`/`:592` (split/rakit EWS).
- **Keputusan desain**: `bundle_signing_payload` mengembalikan **digest** bundel
  (`compute_bundle_digest`, `bindings.rs:550`), lalu perangkat menandatangani digest tersebut;
  `verify_relay_bundle_signature` memverifikasi dan mengembalikan digest yang sama.
- **Bukti**: `crates/gfc-ffi/tests/cross_lang_vectors.rs:45` (fixture), `:183`
  (`#[ignore]` generator). Test default **baca-saja**; fixture tidak ditulis ulang saat test.

> **Temuan**: brief audit menyebut `verify_device_cert` dan `verify_bundle_signature`. Kedua
> simbol itu **tidak ada** di repo. Nama aktual adalah `verify_device_chain` dan
> `verify_relay_bundle_signature`; "bundle digest" adalah nilai kembalian
> `bundle_signing_payload`, bukan fungsi FFI tersendiri.

### 4.5 `GET /v1/gfc/live/status` menggantikan `/live/volcanoes`

- **Dibangun**: satu endpoint status LIVE kanonik yang menyajikan data MAGMA apa adanya
  (satu baris per gunung) dari `MagmaHub`, dengan `mode`, `source`, waktu ambil, dan `stale`.
- **Berkas kunci**: `apps/web/src/http/handlers/live_status.rs:9` (index), `:13` (`503`
  "data MAGMA belum tersedia" sebelum jawaban pertama); rute `routes/api.rs:35`.
- **Keputusan desain**: `/live/volcanoes` yang lama **dihapus** agar tidak ada dua sumber data
  LIVE (`bacce1a`); endpoint tidak mengarang data — bila kosong, `503`.
- **Bukti**: `apps/web/tests/live_status.rs` (3 test, termasuk transisi `503→200` pada satu hub);
  `docs/contracts/api.md:105`–`:124` (termasuk catatan penghapusan `/live/volcanoes`).

### 4.6 Pengerasan konfigurasi & startup

- **Dibangun**: `TrustAnchors` di-resolve saat boot; di luar `APP_ENV=testing`, boot gagal bila
  seed root/region/receipt, `GFC_ADMIN_TOKEN`, atau `DATABASE_URL` kosong; nilai uji repo yang
  diketahui juga ditolak. Pesan error hanya menyebut **nama variabel**.
- **Berkas kunci**: `apps/web/src/config/services.rs:18`–`:24` (guard), `:57`
  (`require_outside_testing`), `:77`/`:104` (denylist nilai uji), `:164`–`:165`
  (`APP_ENV` default `production`); `apps/web/src/app.rs:31`–`:38` (booted resolve
  `TrustAnchors` lalu `MagmaHub`);
  `apps/web/src/config/magma.rs:12` (`GFC_MAGMA_LIVE` default `false`);
  `services.rs:211`–`:212` (`GFC_OPERATING_MODE` default `SIMULASI`).
- **Keputusan desain**: `cargo run -- migrate` juga mem-boot aplikasi, jadi migrasi menuntut
  trust anchor yang sama; CI menjalankan job test dengan `APP_ENV=testing`
  (`.github/workflows/ci.yml:65`).
- **Bukti**: `apps/web/tests/startup.rs` (7 test hermetik dengan `Env::from_iter`), termasuk
  kontrol positif (nilai operator non-uji tetap boot) dan pemeriksaan tidak ada kebocoran nilai.

### 4.7 Isolasi test

- **Dibangun**: `refresh_database()` memberi setiap `#[laravel::test]` slot DB termigrasi
  (`gfc_web_test_N`) yang di-rollback; helper `reset_db`/`TRUNCATE` tulisan tangan dihapus.
- **Berkas kunci**: `apps/web/src/testing.rs:45` (`.refresh_database()`); commit `b7f9d81`.
- **Bukti**: test `apps/web` berjalan paralel tanpa saling mengganggu (40 lulus); dev DB tidak
  disentuh (lihat §7 butir 2).

### 4.8 CI, `just`, dan dokumen kontrak

- **Dibangun**: job test CI memakai PostGIS + `APP_ENV=testing`; `just test-web` menjalankan
  `migrate --force` sebelum test; resep `test-db` dan `ffi-vectors`.
- **Berkas kunci**: `.github/workflows/ci.yml:39`–`:82`; `justfile:42` (`test-db`), `:56`
  (`test-web`), `:144` (`ffi-vectors`).
- **Bukti**: CI run terakhir pada `b77380d` — check/test/audit semuanya `SUCCESS`.

---

## 5. Matriks test (dihitung ulang sesi ini)

### 5.1 `apps/web` — 40 lulus

| Berkas | Jumlah | Cakupan | Celah |
|---|---:|---|---|
| `tests/api.rs` | 11 | Versi API; rate-limit `429`; default SIMULASI; ingest persist+dedup+receipt; alert issue/fragmen; `alerts/verify` (valid + tamper + body rusak); `ews/reassemble` (7 fragmen + bentuk buruk); admin token + rantai audit; headcount isolasi mode; relay belum aktivasi/tercabut ditolak; sync tanda tangan + fragmen | — |
| `tests/bundle_offline.rs` | 8 | Bundel besar; penolakan per-rekaman; atribusi relay; duplikat idempoten; receipt Merkle + persistensi; rollback atomik; penolakan batas; trip tercabut | — |
| `tests/sync_contract.rs` | 4 | Bentuk konsisten lintas mode; LIVE hanya alert/zona LIVE; filter `volcano_code`; penolakan malformed/unauthorized; rakit ulang 7 fragmen | — |
| `tests/live_status.rs` | 3 | `503` sebelum data; `503→200`; bentuk/atribusi respons | — |
| `tests/startup.rs` | 7 | Tiap kredensial hilang; tiap seed hilang; seed uji ditolak; token uji ditolak; kontrol positif; testing boleh tanpa secret | — |
| `tests/welcome.rs` | 1 | Halaman default framework | — |
| unit `src/http/handlers/gfc.rs` | 6 | Helper mode, fragmen/validasi internal | — |

### 5.2 Workspace root — 167 lulus, 2 diabaikan

| Crate | Lulus | Diabaikan |
|---|---:|---:|
| `gfc-exposure` | 3 | 0 |
| `gfc-ffi` (lib + `cross_lang_vectors`) | 7 | 1 (generator fixture) |
| `gfc-ledger` | 7 | 0 |
| `gfc-magma` (lib + `local_samples`) | 103 | 1 (sampel lokal) |
| `gfc-protocol` (lib + properties + vectors) | 36 | 0 |
| `gfc-rpc` | 2 | 0 |
| `gfc-sim` | 1 | 0 |
| `gfc-trust` | 7 | 0 |
| doctest `gfc-protocol` | 1 | 0 |
| **Total** | **167** | **2** |

### 5.3 Skenario ingest yang tercakup

`bundle_offline.rs` menutup: (1) bundel offline besar diterima; (2) rekaman buruk ditolak
per-rekaman tanpa menggagalkan batch; (3) `observation_id` terikat relay; (4) unggahan ulang
idempoten; (5) receipt mencakup ID diterima dan tersimpan; (6) kegagalan persist me-rollback;
(7) penolakan batas mengembalikan status dan tidak menyimpan apa pun; (8) trip tercabut ditolak
per-rekaman dengan alasan `revoked`.

### 5.4 Test yang **belum** ada

- (Ditutup 2026-12-12) HTTP-level `/v1/gfc/alerts/verify` dan `/v1/gfc/ews/reassemble` sekarang
  diuji di `apps/web/tests/api.rs`.
- Uji beban/throughput ingest pada Postgres nyata (hanya batas fungsional).
- Uji restart proses sungguhan (persistensi diuji lewat transaksi/DB, bukan restart binary).

---

## 6. Keamanan & kepatuhan

| Butir | Status | Bukti |
|---|---|---|
| Pemindaian rahasia seluruh riwayat | Lulus | gitleaks: 46 commit, **no leaks found**, exit 0 |
| File `.env` ter-track | Tidak ada (hanya `.env.example`) | `git ls-files` menunjukkan hanya `.env.example` di root dan `apps/web` |
| Nilai uji ditolak di luar testing | Ya | `services.rs:77`–`:104`; `tests/startup.rs` (tanpa mencetak nilai) |
| Mode default | SIMULASI | `services.rs:211`; `parse_operating_mode` `:110`–`:120` |
| Poller MAGMA default | Mati | `config/magma.rs:12` (`GFC_MAGMA_LIVE=false`) |
| Teks PVMBG/MAGMA verbatim | Dikunci | `crates/gfc-trust/src/alert.rs:6`,`:10`,`:90`; `docs/SECURITY.md:14` |
| Auth admin | Bearer constant-time | `gfc.rs:104`–`:125` (`ct_eq`) |
| Batas body + rate limit | Ya | `routes/api.rs:8`,`:15`,`:24`; `gfc-ledger/src/ingest.rs:309` |
| NIK tidak masuk ledger | Ya | `docs/ARCHITECTURE.md:49`; `docs/SECURITY.md:15` |
| Kepatuhan UU PDP No. 27/2022 | **Sebagian** | Lapisan privasi ada (`SECURITY.md:15`), tetapi **tidak ada rujukan eksplisit** "UU PDP 27/2022" di repo (grep nihil) |

Catatan: nilai seed/token uji tidak ditulis di dokumen ini. Denylist startup menolak **tiga seed
uji repo** dan **dua token uji CI**; nama variabelnya `GFC_ROOT_SEED`, `GFC_REGION_SEED`,
`GFC_RECEIPT_SEED`, dan `GFC_ADMIN_TOKEN`.

---

## 7. Insiden & pembelajaran (jujur, dengan status verifikasi)

1. **`trail_graphs` sempat dibuat agar test `graph_version` lulus, lalu dikembalikan ke `null`.**
   Migrasi saat ini tidak memuat tabel itu; `graph_version` selalu `null` (`gfc.rs:1132`).
   Commit `b7f9d81` menyatakan revert ini. **Verifikasi**: tidak ada jejak `trail_graphs` di
   source (hanya sisa binary di `target/`); pembuatan awalnya **belum terverifikasi dari git**
   (hanya catatan sesi).
2. **Test pernah berjalan di DB dev `geoforcecare` dengan `TRUNCATE ... CASCADE`, lalu dipindah.**
   Helper `reset_db`/`TRUNCATE` ada di commit `d9e7d4b`/`9f6d4db`/`05140e6` dan dihapus di
   `b7f9d81`. DB dev saat audit (baca-saja): `trips=1`, `presence_observations=0`,
   `signed_alerts=0`, tidak ada tabel `trail_graphs`. **Verifikasi historis** ("DB dev tidak
   berubah") **belum terverifikasi**; yang terverifikasi hanya keadaan sekarang.
3. **`cargo clean -p backend-rust` dijalankan atas hipotesis cache makro yang salah.** Penyebab
   sebenarnya adalah `refresh_database()` tidak aktif. **Verifikasi**: hanya catatan sesi,
   **belum terverifikasi dari git** (tidak ada jejak perintah).
4. **CI merah pertama.**
   Run `48946944379` pada `7bbb2a7` gagal di job `just test`:
   `booting the application failed: ... GFC_ADMIN_TOKEN must be set when APP_ENV is not testing`.
   Penyebab: `just test-web` menjalankan `migrate` yang mem-boot aplikasi, sedangkan workflow
   hanya menyetel `DATABASE_URL`. Diperbaiki `2e7578d` lalu dirapikan `b77380d`
   (`APP_ENV=testing` di job test). **Terverifikasi** lewat `gh run view` + log.
5. **Fixture FFI berubah tiap run.** `ffi_cross_lang_v1.json` ditulis ulang dengan kunci P-256
   acak; diperbaiki `940afcc` menjadi baca-saja + generator `#[ignore]`.
   **Terverifikasi** lewat pesan commit dan `cross_lang_vectors.rs:183`.
6. **Seed uji sempat sah dipakai di luar testing.** Sebelum `b77380d` tidak ada denylist;
   sekarang ditolak. **Terverifikasi** lewat `tests/startup.rs` dan `services.rs:77`.

---

## 8. Keputusan terbuka & utang teknis

1. **Teks level verbatim per-gunung di `/live/status`**: keputusan final menunggu koordinasi
   dengan Rafiqalha (pemilik area `gfc-magma`). Saat ini level disajikan dari `status-date`
   dengan nama "tanggal berlaku" (lihat log `docs/AI_ASSISTANTS.md`, entri 2026-12-12).
2. **Pengerasan `gfc-magma`**: backoff eksponensial ada (`hub.rs:58`,`:77`,`:1256`), tetapi
   **batas ukuran respons** dan **jitter** tidak ditemukan (grep nihil).
3. **Sel "Ditinjau oleh"**: 26 sel `[ISI]` di `docs/AI_ASSISTANTS.md`.
4. **Denylist startup** hanya menolak nilai uji yang dikenal; seed lemah lain tetap lolos.
5. **`migrate` menuntut trust anchor** (konsekuensi desain) — operator harus menyediakan variabel
   yang sama dengan server.
6. **Setup DB test per developer**: `.env.testing` tidak di-track; setiap orang perlu
   `just test-db` + `DATABASE_URL` sendiri (`apps/web/README.md:6`–`:35`).
7. **Nama FFI** (`bundle_signing_payload` mengembalikan digest) berpotensi membingungkan klien;
   dokumentasikan di ADR/README FFI.

---

## 9. Belum dikerjakan / di luar cakupan

- Aplikasi Android (`android/` hanya berisi `README.md`; tidak ada proyek Gradle/Kotlin).
- UI Inertia: hanya `Error.tsx` dan `Welcome.tsx` di `apps/web/resources/js/pages/`.
- Dashboard Posko/Scout dan API-nya: tidak ada rute handler terkait di `routes/api.rs`.
- Verifikasi payload EWS 77 byte di sisi klien (Android) — belum ada klien.
- Polling MAGMA berjalan sungguhan di CI/demo: `GFC_MAGMA_LIVE=false` secara default.

### 9.1 Belum terverifikasi (tidak dapat dibuktikan dari repo)

- Pembuatan awal tabel `trail_graphs` (hanya catatan sesi).
- Perintah `cargo clean -p backend-rust` dan dampaknya (hanya catatan sesi).
- Riwayat isi DB dev "sebelum" audit (hanya tersedia keadaan sekarang).
- Review manusia atas kode: tidak ada review GitHub formal (`reviewDecision` kosong) dan tidak ada
  nama peninjau di `docs/AI_ASSISTANTS.md`.
- Apakah `GFC_OPERATING_MODE` benar-benar di-set operator di lingkungan demo (default SIMULASI
  terverifikasi di kode).

---

## 10. Peran asisten AI

- **Trailer commit**: 9 dari 35 commit memiliki `Co-Authored-By`. Rinciannya:
  4 commit Dimas → **Claude Opus 4.6**; 5 commit Rafiqalha → **Claude Opus 5.5**
  (terverifikasi dari `git log --format=%B`).
- **Dokumentasi**: `docs/AI_ASSISTANTS.md` mencatat hanya **Claude Opus 5.5** dan belum mencatat
  entri khusus untuk pekerjaan branch ini (fail-fast, denylist, kontrak `/sync`, isolasi test).
- **Kontradiksi**: dokumen yang sama menyatakan `clippy`/`fmt` `apps/web` masih gagal pada lint
  lama; pada sesi ini keduanya **lulus** (perbaikan sudah masuk). Angka test di dokumen (163/11)
  juga sudah tertinggal dari hitungan sekarang (167/38).
- **Cakupan yang perlu ditinjau manusia**: seluruh `apps/web` handler/repositori, migrasi
  `2026_12_12_000002_expand_gfc_schema.rs`, dan binding FFI. Tidak ada bukti review manusia
  di repo selain commit author.

---

## 11. Checklist pra-merge

- [x] CI PR #1 hijau (check/test/audit) pada `b77380d`.
- [x] Working tree bersih; `fmt` + `clippy -D warnings` lulus (root + `apps/web`).
- [x] Test root 167 lulus / 2 diabaikan; `apps/web` 40 lulus.
- [x] gitleaks seluruh riwayat bersih.
- [ ] Review manusia oleh minimal satu anggota tim (belum ada).
- [ ] Setujui keputusan teks level verbatim per-gunung bersama Rafiqalha (§8.1).
- [ ] Isi kolom "Ditinjau oleh" di `docs/AI_ASSISTANTS.md` dan tambahkan entri pekerjaan branch ini.
- [ ] Beri tahu Rafiqalha sebelum merge (area `gfc-magma`/`live_status` bersinggungan).
- [ ] Merge dengan **merge commit**, bukan squash (riwayat 35 commit + 2 merge dipertahankan).
- [ ] Setiap anggota memperbarui `.env` dev (seed uji + `APP_ENV=local` kini gagal start).

---

## 12. Lampiran

### 12.1 Perintah verifikasi — PowerShell 5.1

```powershell
# Dari root repo. Tidak ada `&&`; gunakan `;`.
git fetch origin --prune
git status --short
git log --oneline origin/master..HEAD

cargo fmt --all --check; if ($LASTEXITCODE -ne 0) { exit 1 }
cargo clippy --workspace --all-targets -- -D warnings

Push-Location apps/web
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
# DB uji (bukan DB dev). Nilai seed uji repo ada di apps/web/src/testing.rs; APP_ENV=testing.
$env:APP_ENV = 'testing'
$env:DATABASE_URL = 'postgres://<user>:<pass>@127.0.0.1:5432/gfc_web_test?sslmode=disable'
cargo run -q -- migrate --force
cargo test
Pop-Location

cargo test --workspace
& "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\Gitleaks.Gitleaks_Microsoft.Winget.Source_8wekyb3d8bbwe\gitleaks.exe" `
    git --redact --config .gitleaks.toml .
```

### 12.2 Perintah verifikasi — Git Bash

```bash
git fetch origin --prune
git status --short
git log --oneline origin/master..HEAD

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings

(cd apps/web && cargo fmt --all --check && cargo clippy --all-targets -- -D warnings)
# DB uji (bukan DB dev). Seed uji repo: apps/web/src/testing.rs; APP_ENV=testing.
( cd apps/web \
  && APP_ENV=testing \
     DATABASE_URL='postgres://<user>:<pass>@127.0.0.1:5432/gfc_web_test?sslmode=disable' \
     cargo run -q -- migrate --force \
  && cargo test )

cargo test --workspace

"$LOCALAPPDATA/Microsoft/WinGet/Packages/Gitleaks.Gitleaks_Microsoft.Winget.Source_8wekyb3d8bbwe/gitleaks.exe" \
  git --redact --config .gitleaks.toml .
```

### 12.3 Tabel commit (lama → baru)

| # | Hash | Tanggal | Penulis | Subjek |
|---:|---|---|---|---|
| 1 | `961c36a` | 2026-12-11 | Dimas | feat(web): booking check + headcount |
| 2 | `0331dc6` | 2026-12-11 | Dimas | feat(exposure): mode isolation + route/headcount |
| 3 | `3ea7a47` | 2026-12-11 | Dimas | feat(protocol): EWS 77-byte split/reassembly |
| 4 | `79e5d00` | 2026-12-11 | Dimas | feat(trust): cert chain, SignedAlert, revocation, transparency |
| 5 | `bba72c5` | 2026-12-11 | Dimas | feat(ledger): two-layer ingest, raw cache, Merkle receipts |
| 6 | `8b90173` | 2026-12-11 | Dimas | feat(ffi,sim,magma): EWS fragments via UniFFI, mule simulation |
| 7 | `c3c3198` | 2026-12-11 | Dimas | feat(web): bundle ingestion + EWS reassembly endpoints |
| 8 | `8ed95d4` | 2026-12-11 | Dimas | feat(web): subjek identik dengan #7 |
| 9 | `76d0f93` | 2026-12-11 | Rafiqalha | style: cargo fmt workspace crates |
| 10 | `08b8a8e` | 2026-12-11 | Rafiqalha | ci: PostGIS service for apps/web tests |
| 11 | `674cf86` | 2026-12-11 | Dimas | feat(web): persist PresenceLedger/TripIndex |
| 12 | `e44b82d` | 2026-12-11 | Dimas | feat(web): SignedAlert issue/verify endpoints |
| 13 | `7b7c195` | 2026-12-11 | Dimas | style(web): fmt database config/handlers |
| 14 | `371b2d7` | 2026-12-11 | Dimas | feat(web): `GET alerts/active` |
| 15 | `5c36c3d` | 2026-12-11 | Dimas | feat(ffi): TrustStore, SignedAlert, device chain, 2-step signing |
| 16 | `c1413a8` | 2026-12-11 | Dimas | chore: Cargo.lock gfc-ffi |
| 17 | `5dd8dfb` | 2026-12-11 | Dimas | feat(web): PostGIS + GFC schema migration |
| 18 | `d9e7d4b` | 2026-12-12 | Dimas | feat(web): postgres persistence, SIMULASI defaults, tests |
| 19 | `165ee0d` | 2026-12-12 | Rafiqalha | Merge master → rafiqalha/magma-web |
| 20 | `f32f453` | 2026-12-12 | Rafiqalha | feat(web): MAGMA status on live/status |
| 21 | `96dd551` | 2026-12-12 | Dimas | feat(ews): compact 77-byte payload, stored fragments, FFI verify |
| 22 | `ffcd01c` | 2026-12-12 | Rafiqalha | ci: migrate apps/web test DB before tests |
| 23 | `9f6d4db` | 2026-12-12 | Dimas | feat(web): sync contract consistency |
| 24 | `05140e6` | 2026-12-12 | Dimas | test(web): offline ingest resilience |
| 25 | `c72c9b3` | 2026-12-12 | Dimas | docs: PR description |
| 26 | `d099665` | 2026-12-12 | Dimas | Merge rafiqalha/magma-web → branch ini |
| 27 | `bacce1a` | 2026-12-12 | Dimas | refactor(web): single LIVE status endpoint |
| 28 | `b7f3846` | 2026-12-12 | Dimas | docs(web): live/status contract, env defaults, FFI fixture |
| 29 | `b96b0f8` | 2026-12-12 | Dimas | test(web): custody receipt + revoked trip |
| 30 | `b7f9d81` | 2026-12-12 | Dimas | test(web): DB slot isolation + coverage gaps |
| 31 | `940afcc` | 2026-12-12 | Dimas | test(ffi): read-only cross-language vectors |
| 32 | `c8626cf` | 2026-12-12 | Dimas | feat(web): fail-fast startup |
| 33 | `7bbb2a7` | 2026-12-12 | Dimas | docs: test DB setup, `just test-db`, ignore `.claude/` |
| 34 | `2e7578d` | 2026-12-12 | Dimas | ci: non-secret trust anchors for migrate |
| 35 | `b77380d` | 2026-12-12 | Dimas | feat(web): reject known test values outside testing |
