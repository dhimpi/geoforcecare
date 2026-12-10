# ADR-0003: API MAGMA — sumber resmi, autentikasi, kuota, dan konsekuensi desain

- Status: **Diterima**
- Tanggal: 2026-12-10
- Menjawab pertanyaan terbuka no. 3 (CLAUDE.md §17) dan sebagian no. 5.

## Konteks

Panitia membagikan kredensial tim (satu pasang App ID + Secret Key) beserta dokumentasi API resmi pada
10 Des 2026: <https://documenter.getpostman.com/view/8106830/2sBY4Mu1rW> (koleksi Postman
"MAGMA - OPEN API v2 (Public)"). Aturan pemakaiannya ada di
[`docs/rules/Peraturan_MAGMA_API_Hack_2026.pdf`](../rules/Peraturan_MAGMA_API_Hack_2026.pdf), terutama
KTK §2–§5 dan §8. Fakta dari dokumentasi (dibaca 2026-12-10):

- **Base URL.** Koleksi memakai variabel `{{url}}` tanpa nilai bawaan. Semua contoh URL lengkap di
  dokumentasi (313 kemunculan, untuk `/api/v2/…` dan `/api/public/…`) memakai prefiks
  `https://vsi.esdm.go.id/data`. Host lain yang muncul (`magma.esdm.go.id`, `magma.vsi.esdm.go.id`)
  hanya tautan halaman web dan gambar.
- **Login.** `POST {{url}}/api/login/stakeholder`, dengan `app_id` (UUID) dan `secret_key` sebagai
  *query parameter*. Respons berisi `token`, `type` (`Bearer`), `days_remaining`, dan `expired_at`.
  Galat: 401 (kredensial salah), 403 (App ID nonaktif/kedaluwarsa), 429 (batas login, dengan header
  `Retry-After`).
- **Masa berlaku token** mengikuti masa berlaku App ID, bukan TTL tetap: berakhir di akhir hari
  `expired_at` (00.00 UTC = 07.00 WIB hari berikutnya), atau seketika bila App ID dicabut (401).
  Email panitia: kredensial berlaku sampai **14 Des 2026 07.00 WIB**. KTK §2.10: finalis tetap aktif
  sampai penilaian akhir.
- **Batas login** per App ID, dalam jendela 1 jam sejak percobaan pertama: 1 login sukses dan 10 login
  gagal. Setelah 10 kegagalan, login dengan kredensial benar pun ditolak sampai `Retry-After` lewat.
- **Kuota data** untuk `/api/v2/**`, dihitung per App ID (bukan per IP): 60 permintaan/menit dan
  5.000 permintaan/hari (reset 00.00 UTC = 07.00 WIB). Lewat batas → 429 + `Retry-After`.
- **Endpoint ber-token** (`/api/v2`): status & informasi (daftar gunung api, tingkat aktivitas, tingkat
  aktivitas + tanggal berlaku, laporan khusus, *highlights*), VAR, VEN, VONA, visual (CCTV), seismik
  (helicorder), gerakan tanah, gempa bumi, geohazard dashboard, dan wilayah administratif.
- **Endpoint tanpa token:**
  - `GET /api/public/geohazard/my-location?lat=&lng=` — lookup titik-dalam-poligon: provinsi/kab-kota
    dan zona bahaya yang memuat titik itu, yaitu `volcano` (KRB gunung api, `indga` 1–3),
    `volcano_advisory` (overlay pemodelan, **bukan** KRB, bersifat sementara), gerakan tanah, gempa
    bumi, dan tsunami. Batas 60 permintaan/detik per IP.
  - `/api/public/geohazard/map-layer/wms` — *proxy* WMS GeoServer untuk citra layer peta. Nama layer
    lengkap hanya diberikan lewat kanal resmi atas permintaan; `/api/public/geohazard/map-layer/layers`
    hanya mengembalikan nama *workspace*, dan GetCapabilities dimatikan.
  - CAP v1.2 (XML: VONA, VEN, feed), di-cache publik 30 detik sampai 6 jam.

## Keputusan

1. **Base URL:** `MAGMA_BASE_URL=https://vsi.esdm.go.id/data` di `.env.example`. Nilai ini diambil dari
   contoh URL dokumentasi resmi, bukan tebakan. Bila panitia menyatakan nilai lain, nilai panitia yang
   dipakai dan ADR ini diperbarui.
2. **Endpoint:** `gfc-magma` hanya memanggil endpoint yang tercantum di dokumentasi (KTK §5.1).
   Endpoint yang dipakai beserta alasannya: [ADR-0004](0004-pemakaian-magma.md).
3. **Token:** login sekali; token dan `expired_at` disimpan di `MAGMA_TOKEN_STATE_PATH` (0600, di luar
   repo) dan dipakai ulang sampai kedaluwarsa atau ditolak (401/403). Guard 1×/jam tetap ditegakkan di
   kode (KTK §3.2). Login yang gagal tidak diulang otomatis, karena 10 kegagalan per jam mengunci login.
4. **Rahasia di URL:** URL login memuat `secret_key`, jadi URL permintaan login tidak pernah ditulis ke
   log, *tracing*, atau pesan galat.
5. **Anggaran kuota:** kuota harian lebih ketat daripada kuota per menit (5.000/hari ≈ 3,5
   permintaan/menit rata-rata). Cache *single-flight* per endpoint memakai TTL bawaan 60 s. Dalam kasus
   terburuk tiap endpoint di-refresh 1.440×/hari, jadi paling banyak 3 endpoint yang di-refresh terus
   (≈ 4.320/hari), menyisakan ≈ 680 untuk permintaan sesuai kebutuhan. Respons 429 dihormati lewat
   `Retry-After`; tanpa retry agresif.
6. **Setelah kredensial berakhir** (14 Des 2026 07.00 WIB, kecuali finalis): UI menampilkan data cache
   terakhir beserta waktu pembaruannya dan label "mungkin tidak terkini" (KTK §8.4), bukan galat yang
   tampil sebagai status. Video demo dengan data LIVE direkam sebelum batas itu.
7. **Zona resmi:** dokumentasi tidak menyediakan poligon KRB mentah. Yang tersedia adalah keanggotaan KRB
   per koordinat (`my-location`), dan layer WMS yang nama layernya harus diminta lewat kanal resmi.
   `my-location` dievaluasi pada Hari 1 untuk cek rute saat booking, tetap dengan cache dan dalam batas
   60/detik. `volcano_advisory` tidak pernah ditampilkan sebagai level KRB; `remark`-nya ditampilkan apa
   adanya. Zona dinamis dari teks rekomendasi status (mis. radius X km dari kawah) tetap ditangani
   `gfc-exposure` sesuai CLAUDE.md §6.4. Pembaruan: CAP VEN memuat polygon area bahaya resmi untuk tiap
   letusan dan menjadi sumber zona pertama saat letusan ([ADR-0004](0004-pemakaian-magma.md)).
8. **Path `~`:** loader `.env` umumnya tidak meng-expand `~`, sehingga path seperti `~/.local/state/…`
   bisa jatuh ke folder `~` di dalam repo. Adapter wajib meng-expand `~` atau menolak path relatif.
   `.gitignore` memuat `~/` dan `magma_token.json` sebagai jaring pengaman.

## Konsekuensi

- `.env.example`, `README.md` (Cara memakai API MAGMA), `docs/COMPLIANCE.md` (A1–A10, B8), dan
  `docs/THIRD_PARTY.md` (API eksternal) mengikuti ADR ini.
- Test wajib di `gfc-magma` (Hari 1): guard login 1×/jam; tidak ada login ulang otomatis setelah gagal;
  anggaran kuota dan `Retry-After`; URL login tidak muncul di log; data kedaluwarsa bertanda `stale`.
- Pertanyaan terbuka no. 5 terjawab sebagian: kredensial berakhir 14 Des 2026 07.00 WIB. Jam pasti
  penyerahan dan format video belum diketahui.

## Catatan implementasi (10 Des 2026)

- Klien inti `gfc-magma` selesai: `MagmaClient` (guard login, state token 0600, jeda antar-request),
  daftar putih `endpoints::DOCUMENTED` (43 endpoint GET), dan pesan galat tanpa URL maupun kredensial,
  dengan 25 unit test. Eksplorasi memakai `cargo run -p gfc-magma --example fetch`.
- Login pertama (±21.50 WIB) sukses: `type` Bearer, `expired_at` `2026-12-13 00:00:00`, `days_remaining`
  3. Jadi token berlaku sampai 14 Des 2026 07.00 WIB, cocok dengan email panitia. Secret Key yang
  diterbitkan panitia berbentuk JWT; jangan dikira token bearer.
- Eksplorasi: 42 dari 43 endpoint GET diambil (WMS tidak, karena berupa citra peta) dengan 1 login,
  39 permintaan ber-token, dan 6 permintaan publik, berjeda 3 detik. Respons mentah dan katalognya
  disimpan lokal di `data/cache/` (di-ignore Git, tidak didistribusikan).
- Perilaku yang perlu diketahui:
  - `/api/v2/volcano/{var,ven,vona}/filter` menolak `end_date` = hari ini (HTTP 422), meski dokumentasi
    menulis "cannot be after today"; pakai paling lambat kemarin. Filter gempa dan gerakan tanah
    menerima tanggal hari ini.
  - ID kamera visual memuat `:` (mis. `AMB:PAMB:CCTV:0`); daftar putih mengizinkan karakter itu.
  - Bentuk respons tidak seragam: array di puncak (`volcano/list`, `volcano/var`), `data` + `links` +
    `meta` (VEN, VONA, gempa, gerakan tanah), `success` + `data` (`latest`, visual, wilayah), dan
    `url` + `latest` (`list/status`, dashboard). Parser dibuat per endpoint.
  - `volcano/list` memberi tingkat aktivitas sebagai angka (`ga_status` 1–4), sedangkan `list/status`
    memberi teks resmi (mis. "Level III (Siaga)"). Teks resmi itulah yang ditampilkan apa adanya.
