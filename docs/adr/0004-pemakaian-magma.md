# ADR-0004: Pemakaian data MAGMA — endpoint per fitur dan hubungannya dengan model

- Status: **Diterima** (butir di bagian "Butir terbuka" menunggu keputusan tim)
- Tanggal: 2026-12-10
- Diperbarui: 2026-12-12 — label "Tanggal berlaku" di §3.1
- Diperbarui: 2026-12-13 — arah sektor yang tidak terbaca utuh di §3.3
- Melanjutkan [ADR-0003](0003-api-magma.md) (keputusan 2 dan 7). Dasar: isi respons nyata dari eksplorasi
  10 Des 2026 (tersimpan lokal di `data/cache/`, tidak di-commit) dan kebutuhan di `DESIGN.md` §6–§14.

## Konteks

GFC butuh data MAGMA untuk tiga alur:

1. **Status dan rekomendasi resmi** untuk halaman Live, zona resmi, dan cek rute saat booking.
2. **Deteksi letusan** untuk peringatan bersegel (DESIGN.md §7.2). Pada kasus Marapi 2023 statusnya tetap
   Level II saat letusan terjadi, jadi letusan (VEN), bukan hanya perubahan status, adalah pemicu utama.
3. **Pengetahuan risiko** (KRB) untuk cek rute (pilar 1).

Temuan dari respons nyata yang memengaruhi keputusan:

- `volcano/list/status-date` memberi teks level resmi dan tanggal berlaku per gunung, tetapi per **nama**
  (tanpa kode). Ke-69 nama cocok dengan `volcano/list`, dan levelnya sama dengan `ga_status`.
- `volcano/var` memberi rekomendasi verbatim per gunung, tetapi bisa basi: 65 dari 69 gunung bertanggal
  ≤ 1 hari, sedangkan VAR terakhir IBU berumur 160 hari (padahal VEN-nya terbit setiap hari) dan HOB
  492 hari.
- CAP VEN (`/api/public/cap/ven/{uuid}`) memuat `headline`, `instruction` (rekomendasi), `sent` (sama
  dengan waktu letusan di VEN), `effective`/`expires` (+6 jam), dan **`polygon` area bahaya**. Pada letusan
  Ibu 10 Des 2026: satu lingkaran ±2 km dan satu area sektoral, sesuai teks rekomendasinya ("radius 2 km
  dan perluasan sektoral 3,5 km").
- `home/esdm` membungkus data dalam objek galat Laravel (`exception`, `headers`, `original`).
- `my-location` memberi KRB resmi per titik; `volcano_advisory` adalah overlay pemodelan, bukan KRB.
- Kuota `/api/v2`: 60/menit dan 5.000/hari per App ID (ADR-0003). Endpoint `/api/public` tidak dihitung
  per App ID.

## Keputusan

### 1. Endpoint yang dipakai

| Endpoint | Data yang diambil | Dipakai oleh | Refresh |
|---|---|---|---|
| `/api/v2/volcano/list/status-date` | Teks level resmi + tanggal berlaku; deteksi perubahan status | Live, pemicu DESIGN.md §7.2 | 60 s |
| `/api/v2/volcano/var` | Rekomendasi verbatim + `tanggal` + `noticenumber` per gunung | Live, zona resmi, cek Booking, `SignedAlert` | 15 menit |
| `/api/v2/volcano/list` | Kode, koordinat (titik pusat zona radius), `smithsonian_id`, `since` | Peta, `gfc-exposure` | 6 jam |
| `/api/public/cap/feed` | Entri VEN/VONA baru (tanpa token, di luar kuota App ID) | Pemicu peringatan | 60 s |
| `/api/public/cap/ven/{uuid}` | `sent`, `effective`/`expires`, polygon area bahaya | `SignedAlert` (waktu terbit, masa berlaku), zona saat letusan | Saat ada entri baru |
| `/api/v2/volcano/ven/{id}` | `tingkat_aktivitas` dan `rekomendasi` verbatim | Isi teks `SignedAlert`; dicek sama dengan `instruction` CAP | Saat ada entri baru |
| `/api/v2/volcano/var/{code}/{noticenumber}` | Laporan asal teks rekomendasi | Detail Live, Audit | Sesuai kebutuhan |
| `/api/v2/press-release` (+ `/{route}`) | Laporan khusus perubahan tingkat aktivitas (nomor surat, tanggal) | Live, konteks perubahan status | 10 menit |
| `/api/public/geohazard/my-location` | KRB resmi (`indga` 1–3) per titik | Booking dan Posko (keterangan per segmen jalur) | Sekali per versi graf jalur, disimpan |

**Opsional**, bila waktu cukup: `/api/v2/volcano/visual` (CCTV gunung yang sedang didaki, di Posko; gambar
lewat proxy backend) dan `/api/v2/volcano/vona/latest` (konteks abu vulkanik di Posko).

**Tidak dipakai:**

| Endpoint | Alasan |
|---|---|
| `home/esdm` | Data terbungkus objek galat Laravel; isinya sama dengan status |
| `list/status`, `geohazard-dashboard/gunung-api` | Duplikat `status-date`, tanpa tanggal berlaku |
| `geohazard-dashboard/rektek`, `geohazard-dashboard/statistics` | Ringkasan dashboard, tidak menambah fungsi |
| `volcano/helicorder` (+ render) | Membaca seismogram rawan menjadi penafsiran aktivitas (KTK §8.3) |
| `ground-movement/*`, `earthquake-tsunami/*` | Di luar fokus pendakian gunung api; roadmap |
| `area/*` | `my-location` sudah memberi provinsi dan kabupaten/kota |
| `geohazard/map-layer/*` | Nama layer hanya diberikan lewat kanal resmi |
| `cap/vona/*`, daftar dan pencarian VONA | Untuk penerbangan |
| `volcano/var/{code}` | Riwayat penuh (mis. 5.955 laporan untuk satu gunung), terlalu berat |

### 2. Anggaran kuota per hari (`/api/v2`)

| Sumber | Permintaan |
|---|---|
| `status-date` tiap 60 s | 1.440 |
| `press-release` tiap 10 menit | 144 |
| `var` tiap 15 menit | 96 |
| `volcano/list` tiap 6 jam | 4 |
| Detail sesuai kebutuhan (VEN, VAR, laporan khusus) | ± 50 |
| **Total** | **± 1.730 (± 35% dari 5.000)** |

Di luar kuota App ID: feed CAP tiap 60 s (1.440/hari; di-cache publik 30 s), CAP VEN per entri baru, dan
`my-location` sekali per versi graf jalur. Semua interval ≥ 3 s (KTK §3.4). Angka ini **target**, belum
diukur.

### 3. Aturan tampilan dan zona

1. Level dan rekomendasi tampil verbatim dengan sumber, waktu terbit, dan waktu diambil (KTK §8.1).
   `ga_status` (angka) hanya untuk urutan dan cek konsistensi dengan `status-date`; bila berbeda, yang
   tampil tetap teks `status-date` beserta tanda "perlu verifikasi". Tanggal per gunung dari `status-date`
   berlabel **"Tanggal berlaku"**, istilah MAGMA sendiri (judul endpoint di dokumentasi resmi: "Tingkat
   Aktivitas Gunung Api dan Tanggal Berlaku"), dan tampil apa adanya tanpa tafsiran tambahan seperti
   "berlaku sejak" atau "tanggal laporan terakhir" (KTK §8.3). Berlaku untuk `GET /api/v1/gfc/live/status`
   dan halaman Live; diputuskan 12 Des 2026
   ([PR #1](https://github.com/dhimpi/geoforcecare/pull/1#issuecomment-7655289252)).
2. Rekomendasi yang ditampilkan adalah publikasi resmi terbaru (VAR, VEN, atau laporan khusus), selalu
   dengan jenis dan tanggal publikasinya.
3. Sumber zona, berurutan:
   1. Polygon CAP VEN.
   2. Teks "radius X km dari puncak/kawah" pada rekomendasi, berpusat di koordinat `volcano/list`.
   3. Selain itu (mis. jarak sektoral di sepanjang sungai pada Merapi): zona tidak dibuat; tampil teks
      asli + "perlu verifikasi manual" (DESIGN.md §12). Arah sektor hanya diambil dari delapan arah mata
      angin yang terbaca utuh; arah 16 titik atau kata arah tanpa spasi (mis. "barat-baratlaut" pada
      Soputan, VAR 10 Des 2026) juga masuk butir ini dan tidak dibulatkan ke arah terdekat (diputuskan
      13 Des 2026).
4. Bila `rekomendasi` VEN dan `instruction` CAP untuk kejadian yang sama berbeda, peringatan tidak disegel
   otomatis; tandai "perlu verifikasi".
5. `volcano_advisory` tidak pernah tampil sebagai level KRB dan tidak dipakai sebagai zona.
6. Semua permintaan lewat backend, termasuk endpoint publik dan gambar (KTK §2.6).
7. Setelah kredensial berakhir (14 Des 2026 07.00 WIB, kecuali finalis), tampilkan cache terakhir dengan
   label "mungkin tidak terkini" (ADR-0003 keputusan 6).

### 4. Hubungan dengan model (`ml/`)

Data MAGMA tidak pernah menjadi target atau fitur untuk memprediksi gunung (CLAUDE.md §18, KTK §8.3).
Data itu hanya masuk sebagai **waktu kejadian**, **geometri resmi**, dan **jendela peringatan aktif**, dan
hanya ke dua model:

| Model | Masukan dari MAGMA | Bentuk pemakaian |
|---|---|---|
| `response/` (changepoint + Kaplan-Meier/Cox) | Waktu letusan VEN (= `sent` CAP); titik kawah (`volcano/list`); polygon zona (CAP VEN); `expires` | `alert_unix`; acuan "bergerak menjauh"; akhir jendela pengamatan (sensor kanan) |
| `battery/` (Chronos-2) | Rentang `effective`→`expires` CAP | Rentang mode Siaga di `planned_duty_modes` (tidak langsung; demo T6) |
| `position/` (particle filter) | Tidak ada, sengaja | Posterior digabung dengan zona resmi di `gfc-exposure` |
| `encounter/`, `anomaly/` | Tidak ada | — |

- `gfc-exposure` memotong posterior posisi dengan zona resmi, menghasilkan peluang tiap orang berada di
  zona dan ekspektasi jumlah terpapar ± rentang. Prioritas SAR P1 memakai peluang itu bersama syarat
  "belum bergerak > 15 menit setelah peringatan" (DESIGN.md §10).
- Model gerak particle filter **tidak** berasumsi pendaki patuh setelah peringatan. Kepatuhan diukur oleh
  `response/`, bukan diasumsikan, karena asumsi itu mengecilkan angka keterpaparan.
- Evaluasi memecah latensi: letusan (VEN) → diambil GFC → disegel → diterima ponsel → mulai bergerak.
- Tidak boleh masuk model mana pun: bagian `gempa`, `visual`, dan `klimatologi` pada VAR, frekuensi VEN,
  VONA, helicorder, `statistics`, dan `volcano_advisory`. Keluaran model tidak pernah tampil sebagai
  status; "peluang di zona" tampil terpisah dari kartu status resmi.

### 5. Perluasan `proto/gfc/v1/ml.proto`

Dikerjakan bersama implementasi `response/` (Hari 3):

1. `ResponseRequest` membawa acuan geometri: titik kawah, polygon zona (GeoJSON), dan akhir jendela
   (`expires`). Tanpa ini, "bergerak menjauh" tidak terdefinisi.
2. Waktu terima peringatan per perjalanan (dari bit `alert_ack`) dikirim ke model, supaya waktu reaksi
   manusia terpisah dari waktu diseminasi.

## Butir terbuka (perlu keputusan tim)

- Replay T5 memakai data resmi **historis** Marapi (`code=MAR`, 1–3 Des 2023, lewat `var/filter` dan
  `ven/filter`) sebagai zona dan waktu letusan, menggantikan zona sintetis di CLAUDE.md §10.3. Mode tetap
  SIMULASI dengan label "data historis resmi"; pendaki tetap sintetis. Data ini belum diambil maupun diuji.
- Nama layer WMS (peta KRB) diminta lewat kanal resmi panitia, bila Posko membutuhkan lapisan peta KRB.

## Konsekuensi

- `gfc-magma` (Hari 1): poller latar belakang dengan interval per endpoint seperti tabel di atas, cache
  single-flight, `Attributed<T>`, dan deteksi perubahan (entri CAP baru, selisih `status-date`, laporan
  khusus baru).
- `gfc-exposure`: zona dari polygon CAP atau radius dari teks; KRB per segmen jalur dari `my-location`.
- `gfc-trust`: teks `SignedAlert` dari VEN JSON (`tingkat_aktivitas`, `rekomendasi`), waktu terbit dari
  `sent` CAP, masa berlaku dari `expires` CAP.
- `ml/`: `ml.proto` diperluas (bagian 5) sebelum `DetectResponses` diimplementasikan.
- `docs/COMPLIANCE.md` B1 merujuk bagian 4 ADR ini.
