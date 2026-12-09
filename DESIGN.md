# DESIGN.md — GeoForceCare (GFC)

> Dokumen desain produk, perilaku sistem, dan antarmuka GFC.
> Urutan otoritas bila bertentangan: **peraturan resmi lomba** (`docs/rules/`) → **CLAUDE.md** (aturan teknis & batasan) → **DESIGN.md** (dokumen ini).
> Semua angka ambang di dokumen ini adalah **nilai awal** yang wajib dikalibrasi lewat simulasi/uji lapangan, kecuali disebut lain. Jangan menampilkannya sebagai hasil terukur.

---

## Daftar isi

- Bagian I — Produk: ringkasan, masalah, pengguna, prinsip, konsep
- Bagian II — Perilaku sistem: siklus perjalanan, rantai EWS, jaringan, daya, data sains, prioritas SAR, kepercayaan & privasi, kegagalan
- Bagian III — Pengalaman & antarmuka: peta layar, spesifikasi layar, pola ketidakpastian, token desain, komponen, bahasa, peta, aksesibilitas
- Bagian IV — Lampiran: metrik, glosarium, keputusan & pertanyaan terbuka

---

# Bagian I — Produk

## 1. Ringkasan

**Satu kalimat:** GeoForceCare memastikan tidak ada satu pun orang di gunung yang terlupakan saat bahaya datang, bahkan ketika sinyal hilang.

**Satu paragraf:** GFC adalah infrastruktur kehadiran untuk kawasan gunung api. Status dan rekomendasi resmi dari MAGMA Indonesia (PVMBG) dipakai apa adanya; GFC menambahkan apa yang selama ini tidak ada: catatan terpercaya tentang **siapa** berada **di mana**, apakah mereka **sudah menerima** peringatan, dan apakah mereka **sudah bergerak**. Ponsel pendaki saling menitipkan "tanda hadir" lewat Bluetooth seperti estafet, sehingga sistem tetap bekerja di jalur tanpa sinyal, tanpa alat tambahan.

**Untuk orang awam:** "Buku absensi digital untuk orang di gunung, yang tetap bisa diisi dan dibaca walaupun tidak ada sinyal."

## 2. Masalah

- Peringatan resmi sering **sudah ada**, tetapi tidak berubah menjadi tindakan di tingkat izin jalur dan individu.
- Saat kejadian, tidak ada **satu angka kebenaran** tentang berapa orang yang masih di atas.
- Kasus acuan: erupsi Marapi, 3 Desember 2023. Status Level II berlaku sejak 2011 dengan larangan radius 3 km; jalur dibuka kembali Juli 2023; 75 pendaki berada di sekitar kawah dan 23 meninggal; data korban simpang siur keesokan harinya.
- Kegagalan ada di **pilar 3 (diseminasi) dan 4 (kesiapan respons)** EWS, bukan di pilar 2 (pemantauan).

## 3. Pengguna & kebutuhan

| Peran | Kebutuhan utama | Titik sentuh GFC |
|---|---|---|
| **Pendaki** | Tahu bila rutenya berbahaya; menerima peringatan; meminta tolong | Aplikasi Android (otomatis, minim interaksi) |
| **Pemandu / ketua kelompok** | Tahu anggota kelompok lengkap; meneruskan peringatan | Aplikasi Android (sama, dengan tampilan kelompok) |
| **Petugas pos / ranger** | Check-in/out; menjadi titik unggah | Ponsel petugas dalam mode Gateway |
| **Posko SAR (Basarnas/BPBD)** | Headcount, posisi terakhir, urutan prioritas | Dashboard web Posko |
| **Pengelola taman nasional** | Booking aman; kepatuhan rekomendasi PVMBG; data kuota | Mock booking, laporan |
| **Warga KRB** (fase berikut) | Peringatan saat BTS roboh | Aplikasi yang sama dalam mode warga |
| **Asuransi / operator wisata** | Bukti kehadiran yang sah | API bukti kehadiran (roadmap) |
| **Juri lomba** | Melihat & menguji sistem | Akun demo per peran, skenario T1–T6 |

## 4. Prinsip desain

1. **Menjadi sistem, bukan sistem untuk sistem.** Semua layar adalah jendela ke satu catatan kebenaran yang sama.
2. **Status resmi apa adanya.** GFC tidak pernah mengubah, menafsirkan ulang, atau memprakirakan status gunung.
3. **Memodelkan manusia, bukan gunung.** Data sains hanya untuk posisi, kelompok, baterai, dan respons manusia.
4. **Jujur tentang ketidakpastian.** Tampilkan rentang dan umur data, bukan titik palsu yang tampak pasti.
5. **Tanpa alat tambahan, tanpa ketergantungan pihak ketiga komersial.** Ponsel yang sudah dibawa adalah jaringannya.
6. **Baterai milik pendaki.** GFC tidak boleh menjadi penyebab ponsel mati.
7. **Privasi sebagai bawaan.** Identitas tidak pernah dipancarkan; data hanya aktif selama perjalanan.
8. **Bisa diaudit siapa pun.** Setiap kunci, peringatan, dan penolakan tercatat dan bisa diverifikasi.
9. **LIVE ≠ SIMULASI.** Dua dunia yang tidak pernah bercampur di satu layar.
10. **Terbuka untuk jalur baru.** Satelit, LoRa, atau tag bisa ditambahkan kelak tanpa mengubah inti.

## 5. Konsep sistem

```
KLIEN      Pendaki · Warga KRB · Posko SAR/BPBD · Booking/Asuransi      ← membaca satu catatan
             ▲                                         ▼ input resmi: MAGMA · PVMBG (apa adanya)
INTI GFC   Protokol · Akar kepercayaan · Ledger kehadiran · Mesin keterpaparan
             ▲
JARINGAN   Titip-menitip antarponsel · Pendaki turun (kurir) · Ponsel petugas pos · [opsional: satelit/LoRa/tag]
```

| Istilah teknis | Bahasa awam (untuk UI & pitch) |
|---|---|
| Beacon | Tanda hadir |
| Bundel / DTN | Titipan / titip pesan estafet |
| Data mule | Kurir (pendaki yang turun) |
| Ledger kehadiran | Buku absensi |
| Akar kepercayaan / tanda tangan | Segel digital |
| Keterpaparan | Berada di wilayah berbahaya |
| Headcount | Jumlah orang di atas |
| Non-responder | Belum bergerak setelah peringatan |
| Overdue | Terlambat kembali |

---

# Bagian II — Perilaku sistem

## 6. Siklus hidup perjalanan

### 6.1 Status perjalanan (state machine)

| Status | Masuk ketika | Keluar ketika |
|---|---|---|
| `DIPESAN` | Booking dibuat | Check-in di gerbang → `AKTIF`; dibatalkan → `DIBATALKAN` |
| `AKTIF` | Tag/ponsel diaktifkan di gerbang | Check-out → `SELESAI`; jadwal terlewati → `TERLAMBAT`; SOS → `SOS` |
| `TERLAMBAT` | Tidak terdeteksi di titik/waktu yang direncanakan + margin | Terdeteksi lagi → `AKTIF`; check-out → `SELESAI`; SOS → `SOS` |
| `SOS` | Tombol SOS ditekan (diterima server lewat jalur apa pun) | Ditutup petugas posko (dengan catatan) |
| `SELESAI` | Check-out di pos | — (data masuk masa retensi) |
| `DIBATALKAN` | Booking dibatalkan | — |

### 6.2 Momen per momen

| Momen | Yang terjadi di sistem | Yang dilihat pengguna |
|---|---|---|
| **Booking** | Rute dicek terhadap zona resmi saat ini | Hasil cek: aman / melewati zona larangan (dengan teks rekomendasi resmi) |
| **Check-in gerbang** | Ponsel diaktifkan; kunci perjalanan dibuat; zona & peringatan terbaru diunduh ke ponsel | "Perlindungan aktif" + jadwal kembali |
| **Di jalur** | Ponsel memancarkan tanda hadir; menitip & membawa titipan saat berpapasan; unggah saat ada sinyal | Status jaringan sederhana (jumlah pendaki di sekitar, titipan menunggu) |
| **Di area camping** | Mode hemat; tukar titipan hanya saat ada yang baru (§8.3) | Tidak ada gangguan |
| **Turun** | Ponsel menjadi kurir; ambil titipan dari koordinator camp | — |
| **Check-out** | Perjalanan ditutup; ID samaran berhenti; data masuk retensi | "Perjalanan selesai, terima kasih" |

## 7. Rantai EWS

### 7.1 Empat pilar

| Pilar | Pemilik | Peran GFC |
|---|---|---|
| 1. Pengetahuan risiko | GFC | Cek rute saat booking; peta keterpaparan; waktu menuju aman |
| 2. Pemantauan & prakiraan | **PVMBG** | Mengambil status & rekomendasi MAGMA **apa adanya** |
| 3. Diseminasi | GFC | Peringatan bersegel menyebar lewat server dan estafet antarponsel |
| 4. Kesiapan respons | GFC | Headcount; siapa bergerak/diam; prioritas SAR; deteksi terlambat |

### 7.2 Urutan saat status resmi berubah

1. `gfc-magma` mendeteksi perubahan (dari cache yang diperbarui sesuai aturan).
2. Teks rekomendasi diubah menjadi zona **hanya bila polanya jelas** (radius dari kawah, perluasan sektoral); jika tidak, zona ditandai "perlu verifikasi manual" dan **teks aslinya tetap tampil**.
3. `gfc-exposure` menghitung siapa yang mungkin berada di zona (pakai sebaran posisi dari particle filter).
4. `gfc-trust` menyegel peringatan (isi resmi verbatim + waktu terbit + waktu diambil + masa berlaku).
5. Peringatan dikirim: ke ponsel yang terhubung (sinkronisasi) dan ke jalur tanpa sinyal lewat estafet.
6. Ponsel menampilkan peringatan dan menandai "sudah menerima" di tanda hadir berikutnya.
7. Layanan ML memantau siapa bergerak menjauh; yang diam masuk daftar non-responder.
8. Dashboard Posko memperbarui headcount dan prioritas.

### 7.3 Letak model pada rantai

| Tahap | Model / logika | Jenis |
|---|---|---|
| Ingest (gerbang masuk data) | Deteksi anomali: aturan kewajaran + Isolation Forest | Model ringan + aturan |
| Pilar 1 | Particle filter + graf perjumpaan → sebaran posisi & kelompok | Model |
| Pilar 1 | Ekspektasi jumlah orang terpapar ± rentang | Perhitungan |
| Pilar 2 | **Tidak ada model** (dilarang memprediksi gunung) | — |
| Pilar 3 | Segel + geofence offline di ponsel | Aturan |
| Pilar 4 | Changepoint (siapa mulai bergerak) + survival analysis (kurva respons) | Model |
| Pilar 4 | Chronos-2 (kapan baterai habis) | Model |
| Pilar 4 | Deteksi terlambat (jadwal vs terakhir terlihat) | Aturan |
| Pilar 4 | Urutan prioritas SAR (§10) | Aturan transparan |

Semua model berjalan di **server**. Ponsel hanya menjalankan aturan sederhana (geofence, mode daya, estimasi baterai linier lokal).

## 8. Jaringan & pertukaran data

### 8.1 Tanda hadir vs titipan

- **Tanda hadir (beacon, 13 byte):** siaran. Sekali pancar, didengar semua ponsel di sekitar. Tidak perlu koneksi.
- **Titipan (bundel):** kumpulan tanda hadir orang lain yang dibawa. Butuh koneksi singkat antar dua ponsel. Ini yang mahal, jadi diatur ketat.

### 8.2 Saat berpapasan di jalur

1. Ponsel mendeteksi tetangga baru → mode **Burst** beberapa detik.
2. Bertukar **ringkasan** isi titipan (daftar ID yang dimiliki).
3. Hanya titipan yang belum dimiliki yang dikirim.
4. Jumlah salinan dibatasi (beberapa kurir saja, bukan semua orang).
5. Prioritas kirim: SOS → tanda "sudah menerima peringatan" → posisi terbaru per orang → sisanya.
6. Titipan kedaluwarsa setelah 48 jam.

### 8.3 Saat semua berkumpul di area camping

**Pertukaran tidak terjadi terus-menerus.**

| Fase | Perilaku |
|---|---|
| Tiba | Ponsel diam → mode **Camp**; tukar titipan dengan yang baru ditemui |
| Konvergen | Semua ponsel memegang titipan yang sama → ringkasan identik → **tidak ada yang dikirim** |
| Tenang | Hanya tanda hadir dengan interval panjang; pindai sebentar; GPS mati; tanpa koneksi |
| Ada pemicu | Pendaki baru tiba · peringatan bersegel baru · SOS · ada yang bersiap turun |

Mekanisme pendukung:
- **Koordinator camp bergilir.** Satu ponsel (baterai tertinggi; seri → ID acak; ponsel petugas/pemandu diutamakan) menjadi titik kumpul titipan. Yang lain cukup bertukar sekali dengannya. Digilir **tiap jam** agar beban baterai merata.
- **Kompresi kehadiran.** Kehadiran di camp disimpan sebagai **satu rekaman interval** ("ID X ada di camp 17.40–05.10"), bukan ratusan tanda hadir berulang.
- **Interval adaptif kepadatan.** Makin banyak tetangga, makin jarang tiap ponsel memancar, agar kanal tidak sesak.
- **Propagasi tanda terima.** Bila satu ponsel di camp mendapat sinyal dan mengunggah, tanda terima server disebarkan balik; ponsel lain **menghapus titipan yang sudah sampai** dan tidak membawanya turun sia-sia.
- **Malam hari:** interval diperpanjang lagi, kecuali mode Siaga.
- **SOS atau peringatan baru:** semua aturan hemat dikesampingkan; sebar lewat koordinator dalam satu putaran.

### 8.4 Pendaki yang naik sendirian dan tidak berpapasan

Batasan fisika: tanpa sinyal, tanpa ponsel lain dalam jangkauan, dan tanpa jalur opsional, tanda hadirnya tidak didengar siapa pun. Jaring pengaman:

1. **Deteksi terlambat (utama).** Jadwal dari booking dibandingkan dengan waktu terakhir terlihat. Lewat batas → status `TERLAMBAT` → posko diberi tahu. Tidak butuh sinyal dari pendaki.
2. **Sebaran posisi yang jujur.** Posisi terakhir + rencana rute + kecepatan wajar di lereng → sebaran kemungkinan yang **melebar seiring waktu**. UI: "tidak terkonfirmasi sejak 3 jam 20 menit".
3. **Geofence offline.** Zona & peringatan terakhir disimpan di ponsel saat check-in/sinkronisasi. Bila GPS masuk zona, ponsel memperingatkan **tanpa sinyal**, sambil menampilkan "status terakhir diperbarui X jam lalu".
4. **SOS yang menunggu.** SOS menaikkan frekuensi pancar dengan prioritas tertinggi; pendaki **pertama** yang lewat membawanya turun. Dikomunikasikan jujur: bisa tertunda.
5. **Unggah retrospektif.** Jejak lengkap terunggah saat mendapat sinyal.

Kebijakan (bukan syarat sistem): pengelola dapat mewajibkan jalur opsional (perangkat satelit/sewa) khusus pendakian solo di gunung berisiko tinggi. Banyak gunung (mis. Semeru) sudah mewajibkan pendakian berkelompok dengan pemandu.

### 8.5 Ponsel petugas pos (Gateway)

Pindai terus, unggah langsung, simpan lokal bila server tidak terjangkau, menjadi koordinator camp bila menginap.

### 8.6 Jalur opsional (roadmap)

Satelit di ponsel, tag satelit (format 13 byte kompatibel), LoRa. Diterima inti sebagai jalur tambahan; **tidak didemokan sebagai fitur jadi**.

## 9. Mode daya

| Mode | Pemicu | Pancar | Pindai | GPS | Relay |
|---|---|---|---|---|---|
| Camp | Diam > 20 menit | Jarang | Jendela pendek | Mati | Hanya saat pemicu |
| Trek | Bergerak | Rutin | Rendah | Per perubahan segmen jalur | Ya |
| Burst | Tetangga baru | — | Rapat beberapa detik | — | Tukar titipan |
| Siaga | Peringatan aktif / SOS | Tertinggi | Rapat | Lebih sering | Prioritas |
| Cadangan | Baterai < ambang (awal: 15%) | SOS jarang | Minimal | Mati | **Berhenti** |
| Gateway | Ponsel petugas | Rutin | Terus | Sesuai kebutuhan | Unggah langsung |

**Perencana anggaran energi:** jadwal mode yang direncanakan dimasukkan ke Chronos-2 sebagai kovariat; pilih jadwal paling informatif yang menjaga perkiraan baterai saat estimasi waktu turun **≥ 20%** (nilai awal).
**Target desain:** overhead ≤ 3%/jam di mode Trek — **wajib diukur** di ≥ 3 model ponsel.

## 10. Prioritas SAR (aturan transparan)

Urutan tingkat (nilai ambang awal, dapat dikonfigurasi, ditampilkan di UI sebagai "alasan prioritas"):

| Tingkat | Syarat |
|---|---|
| **P0** | SOS aktif |
| **P1** | Peluang berada di zona resmi ≥ 50% **dan** belum bergerak > 15 menit setelah peringatan |
| **P2** | Perkiraan baterai (p50) habis < 2 jam **dan** tidak terkonfirmasi > 60 menit |
| **P3** | Status `TERLAMBAT` |
| **P4** | Tidak terkonfirmasi > 3 jam |
| — | Lainnya |

Pemecah seri di tingkat yang sama: peluang berada di zona tertinggi → waktu tak terkonfirmasi terlama → baterai tercepat habis.
Setiap baris prioritas di UI **wajib** menampilkan alasannya (mis. "Di zona larangan · belum bergerak 22 menit"). Tidak ada skor kotak hitam.
Fase 2: TabPFN-v2 dapat menggantikan aturan ini **setelah** ada data insiden berlabel — dan tetap harus bisa dijelaskan.

## 11. Kepercayaan & privasi

- **Segel digital** pada setiap tanda hadir, titipan, tanda terima, dan peringatan. Yang tidak bersegel atau rusak ditolak.
- **Peringatan palsu** (hoaks) ditolak ponsel; ini sama penting dengan peringatan itu sendiri.
- **ID samaran berganti tiap 15 menit**; isi tanda hadir terenkripsi; perantara tidak bisa membaca titipan.
- **Minimisasi data:** NIK tidak masuk catatan kehadiran (hanya token booking); lokasi hanya selama perjalanan; retensi terbatas; agregat anonim untuk evaluasi.
- **Akses berbasis peran:** SAR melihat semua saat insiden aktif; asuransi hanya bukti kehadiran untuk klaim.
- **Audit publik:** log berantai yang bisa diverifikasi dari halaman Audit.

## 12. Kegagalan & degradasi

| Kegagalan | Perilaku sistem | Yang tampil |
|---|---|---|
| MAGMA tidak bisa diakses | Pakai cache terakhir; jangan login ulang di luar aturan | Lencana "mungkin tidak terkini" + waktu ambil terakhir |
| Server GFC mati | Ponsel & gateway menyimpan titipan; unggah saat pulih | Ponsel: "titipan menunggu: N" |
| Layanan ML mati | Fallback: posisi terakhir + aturan tanpa model | Posko: "estimasi tidak tersedia, menampilkan posisi terakhir" |
| Peta gagal dimuat | Daftar tetap berfungsi tanpa peta | Pesan singkat + daftar prioritas penuh |
| Jam ponsel salah | Server memakai waktu terima relay; jendela epoch toleran | — |
| Ponsel pendaki mati | Kurva baterai terakhir + deteksi terlambat | "Kemungkinan ponsel mati sejak ±14.30" |
| Teks rekomendasi tidak bisa dipetakan ke zona | Zona tidak dibuat | Teks resmi + "perlu verifikasi manual" |
| Peringatan kedaluwarsa | Ponsel berhenti menampilkannya sebagai aktif | "Peringatan berakhir pukul …" |

---

# Bagian III — Pengalaman & antarmuka

## 13. Peta layar

### 13.1 Web (Inertia React)

| Layar | Peran | Tujuan |
|---|---|---|
| **Live** | Publik | Status resmi MAGMA apa adanya |
| **Posko** | SAR/BPBD | Peta, headcount, prioritas, detail orang |
| **Booking** | Pendaki/pengelola (mock) | Cek rute vs zona resmi |
| **Audit** | Publik/juri | Log berantai, pencabutan, penolakan |
| **Evaluasi** | Juri/tim | Metrik hasil simulasi & pengukuran |
| **Simulasi** | Tim/juri | Jalankan replay & serangan uji |
| **Masuk** | Semua | Akun demo per peran |

### 13.2 Android (Kotlin + Compose)

| Layar | Tujuan |
|---|---|
| **Pengenalan & izin** | Menjelaskan kenapa butuh Bluetooth, lokasi, notifikasi — bahasa sederhana |
| **Aktivasi** | Pindai QR/kode booking di gerbang |
| **Beranda** | Status perlindungan, jadwal kembali, status jaringan, tombol SOS |
| **Peringatan** | Tampilan penuh peringatan bersegel |
| **SOS** | Konfirmasi tahan-tekan + status terkirim/menunggu |
| **Kelompok** (pemandu) | Anggota terlihat di sekitar |
| **Gateway** (petugas) | Jumlah titipan diterima/diunggah |

## 14. Spesifikasi layar penting

### 14.1 Posko (desktop, ≥ 1280 px)

```
┌──────────────────────────────────────────────────────────────────────────┐
│ Bar atas: Gunung ▾ · Mode [LIVE|SIMULASI] · Status resmi (verbatim) · ⓘ │
├───────────────┬──────────────────────────────────────┬───────────────────┤
│ Ringkasan     │ PETA                                 │ PRIORITAS         │
│ • Di atas: 21 │ zona resmi · awan posisi · jalur     │ P0 … alasan       │
│   (18–23)     │ titik terakhir terlihat              │ P1 … alasan       │
│ • Di zona: 6  │                                      │ P2 … alasan       │
│ • Belum gerak │                                      │ …                 │
│ • Terlambat   │                                      │                   │
│ • SOS         │                                      │                   │
├───────────────┴──────────────────────────────────────┴───────────────────┤
│ Panel detail orang (saat dipilih): terakhir terlihat · sebaran posisi ·   │
│ baterai (rentang) · kelompok · riwayat · alasan prioritas                │
└──────────────────────────────────────────────────────────────────────────┘
```
- Angka headcount **selalu** dengan rentang bila ada ketidakpastian.
- Mode SIMULASI: watermark diagonal + bar atas berwarna berbeda.
- Penyangkalan resmi di bar atas (ikon ⓘ membuka teks lengkap) dan di kaki halaman.

### 14.2 Peringatan di ponsel — anatomi wajib (urutan dari atas)

1. Label mode bila SIMULASI: **"SIMULASI — BUKAN KEJADIAN NYATA"**
2. Nama gunung
3. **Level status — verbatim** dari MAGMA
4. **Rekomendasi — verbatim** dari MAGMA
5. Sumber: **"MAGMA Indonesia, PVMBG"**
6. Diterbitkan: pukul … · Diterima ponsel ini: pukul …
7. Bila ponsel berada di zona: "Anda berada di dalam wilayah yang disebut rekomendasi resmi" (tanpa instruksi evakuasi buatan GFC)
8. Penyangkalan: **"Bukan kanal peringatan resmi PVMBG."**
9. Tombol: "Saya sudah membaca" (mengisi tanda sudah menerima)

Tidak boleh: memparafrasekan status, menambah instruksi evakuasi sendiri, memakai logo PVMBG/Badan Geologi.

### 14.3 Hasil cek booking

- **Aman:** "Rute tidak melewati wilayah yang dilarang menurut rekomendasi resmi saat ini (diperbarui pukul …)."
- **Melewati larangan:** sorot segmen rute di peta + kutip rekomendasi resmi + "Silakan pilih rute lain atau hubungi pengelola."
- **Data tidak terkini:** tampilkan peringatan umur data sebelum hasil.

### 14.4 Audit

- Kepala rantai terakhir (hash + waktu + segel) dan tombol **"Verifikasi rantai di browser ini"**.
- Penghitung penolakan per alasan: segel salah · diputar ulang · lokasi tidak wajar · dicabut · di luar waktu.
- Daftar pencabutan bertanggal.

## 15. Pola ketidakpastian & kesegaran data

| Situasi | Cara tampil |
|---|---|
| Posisi dengan ketidakpastian | Awan titik/area + lingkaran radius 90%; teks "± 400 m" |
| Jumlah orang | "21 (18–23)" |
| Baterai | "habis ±15.40 (14.50–16.30)" |
| Tidak terkonfirmasi | "tidak terkonfirmasi sejak 3 j 20 m" |
| Data titipan tertunda | Waktu asli kejadian + "diterima 2 j kemudian" |

**Lencana kesegaran kehadiran** (nilai awal): segar < 15 menit · menua 15–60 menit · lama ≥ 60 menit. Selalu ikon + teks, tidak hanya warna.
**Kesegaran data MAGMA:** lewat `MAGMA_STALE_AFTER_SECS` → lencana "mungkin tidak terkini".
Kata yang dilarang bila tidak benar: "real-time", "pasti", "aman" (tanpa keterangan sumber dan waktu).

## 16. Token desain

### 16.1 Warna — tema gelap (Posko, Evaluasi, materi presentasi)

| Token | Hex | Pakai untuk |
|---|---|---|
| `bg` | `#070B14` | Latar halaman |
| `surface` | `#0D1524` | Panel/kartu |
| `surface-sunken` | `#0A1220` | Kartu di dalam panel |
| `border` | `#1E2A3F` | Garis panel |
| `text` | `#E6EDF7` | Teks utama |
| `text-muted` | `#94A3B8` | Teks sekunder (minimum untuk teks kecil) |
| `gfc` | `#22D3EE` | Identitas GFC, aksi utama, data GFC |
| `network` | `#2DD4BF` | Jaringan/kehadiran |
| `official` | `#F59E0B` / teks `#FCD34D` | **Hanya** untuk data resmi MAGMA/PVMBG |
| `warning` | `#FB923C` | Peringatan/perhatian GFC |
| `danger` | `#F87171` | SOS, korban, kesalahan |
| `ok` | `#34D399` | Berhasil/terverifikasi |
| `sim` | `#A78BFA` | Penanda mode SIMULASI |

### 16.2 Warna — tema terang (Android siang hari, Booking, Live)

| Token | Hex |
|---|---|
| `bg` | `#F8FAFC` |
| `surface` | `#FFFFFF` |
| `border` | `#E2E8F0` |
| `text` | `#0F172A` |
| `text-muted` | `#475569` |
| `gfc` | `#0E7490` |
| `network` | `#0F766E` |
| `official` (teks) | `#92400E` di latar `#FEF3C7` |
| `warning` | `#C2410C` |
| `danger` | `#B91C1C` |
| `ok` | `#15803D` |
| `sim` | `#6D28D9` |

Aturan: warna `official` **tidak boleh** dipakai untuk apa pun yang bukan data resmi. Setiap pasangan teks/latar harus ≥ 4.5:1 (teks ≥ 24 px: ≥ 3:1) — verifikasi dengan alat cek kontras sebelum rilis.

### 16.3 Tipografi

- **Judul & angka besar:** Space Grotesk (500/600/700). **Teks:** Inter (400/500/600). Keduanya lisensi OFL — **self-host** (tanpa CDN pihak ketiga saat runtime; posko bisa offline).
- Android: Inter untuk semua teks; ukuran minimum 14 sp; teks peringatan ≥ 18 sp.
- Skala web (px): 12 · 13 · 14 · 16 · 18 · 20 · 24 · 34 · 56. Line-height teks 1.5–1.6.
- Angka tabular (`font-variant-numeric: tabular-nums`) untuk headcount, waktu, dan baterai.

### 16.4 Ruang, sudut, kedalaman

- Grid 8 px; jarak dalam kartu 16–24 px; jarak antar-kartu 12–16 px.
- Radius: kontrol 8 px · kartu 12 px · panel 14–16 px · pil 999 px.
- **Tanpa bayangan dan gradien dekoratif.** Hierarki lewat warna permukaan dan garis.

### 16.5 Ikon

- Web: Lucide (ISC). Android: Material Symbols (Apache-2.0). Gaya garis (outline), 20–24 px.
- Ikon selalu disertai label untuk status penting (SOS, zona, kesegaran).

## 17. Komponen inti

| Komponen | Isi & keadaan |
|---|---|
| **Kartu status resmi** | Gunung · level verbatim · rekomendasi verbatim · sumber · terbit · diambil · lencana kesegaran · warna `official` |
| **Kartu headcount** | Angka + rentang · subjudul (di zona, belum bergerak, terlambat, SOS) |
| **Baris prioritas** | Tingkat (P0–P4) · nama/ID singkat · alasan · umur data · aksi "lihat" |
| **Panel orang** | Terakhir terlihat · sebaran posisi · baterai (rentang) · kelompok · riwayat · alasan prioritas |
| **Lencana kesegaran** | segar / menua / lama · ikon + teks |
| **Lencana mode** | LIVE / SIMULASI · SIMULASI selalu warna `sim` + teks |
| **Banner penyangkalan** | Teks baku (§18.2) · tidak bisa ditutup permanen di layar Live/Posko |
| **Tombol SOS** | Tahan 2 detik · umpan balik getar · status "terkirim" / "menunggu pendaki lain lewat" |
| **Status jaringan (ponsel)** | Pendaki di sekitar · titipan menunggu · terakhir unggah |
| **Hasil cek rute** | Aman / melewati larangan / data tidak terkini |
| **Verifikator rantai** | Hash kepala · tombol verifikasi · hasil lolos/gagal |

## 18. Bahasa & teks

### 18.1 Nada

Tenang, jelas, tidak menakut-nakuti, tidak menggurui. Kalimat pendek. Tanpa istilah teknis di layar pendaki. Selalu sebut sumber dan waktu.

### 18.2 Teks baku (jangan diubah tanpa ADR)

- Penyangkalan: **"Bukan kanal peringatan resmi PVMBG. Status dan rekomendasi gunung api ditampilkan apa adanya dari MAGMA Indonesia, PVMBG."**
- Sumber: **"Sumber: MAGMA Indonesia, PVMBG"**
- Data lama: **"Data mungkin tidak terkini — terakhir diambil pukul {jam}."**
- Simulasi: **"SIMULASI — BUKAN KEJADIAN NYATA"**
- SOS menunggu: **"SOS tersimpan. Akan terkirim saat ada sinyal atau pendaki lain di dekat Anda."**
- Tidak terkonfirmasi: **"Tidak terkonfirmasi sejak {durasi}."**

### 18.3 Format

- Waktu: "pukul 14.54 WIB" (WIB/WITA/WIT sesuai lokasi gunung); tanggal "3 Des 2023".
- Angka: pemisah ribuan titik, desimal koma ("1.250", "3,5 km").
- Jarak: m di bawah 1 km, km di atas.

## 19. Desain peta

- MapLibre GL JS + deck.gl; tile **PMTiles self-host** dari data OpenStreetMap; atribusi "© kontributor OpenStreetMap" selalu tampil.
- Urutan lapisan (bawah → atas): peta dasar → hillshade/kontur (jika DEM tersedia) → jalur pendakian → **zona resmi** (`official`, isian transparan + garis tegas + label sumber) → awan posisi (`network`) → titik terakhir terlihat → SOS (`danger`, ikon + label) → label.
- Zona SIMULASI memakai `sim` dengan pola garis putus-putus; tidak pernah tampil di mode LIVE.
- Klik titik/awan → membuka panel orang.

## 20. Aksesibilitas

- Kontras ≥ 4.5:1 untuk teks normal; status tidak hanya dibedakan warna (selalu ikon/teks).
- Target sentuh Android ≥ 48 dp; tombol SOS ≥ 72 dp.
- Mendukung pembaca layar: label pada ikon, urutan fokus logis di web, elemen interaktif asli (`button`, `a`).
- Layar pendaki terbaca di bawah matahari (tema terang default di siang hari) dan tidak menyilaukan di malam hari (tema gelap otomatis).
- Peringatan juga diumumkan dengan getar dan suara notifikasi standar sistem — tidak meniru sirene resmi.

---

# Bagian IV — Lampiran

## 21. Metrik evaluasi (semua hasil pengukuran; tulis "[BELUM DIUKUR]" bila belum)

| Metrik | Sumber | Ditampilkan di |
|---|---|---|
| Waktu sampai headcount pasti | Replay Marapi (sintetis) | Evaluasi |
| Recall keterpaparan (booking & saat peringatan) | Replay | Evaluasi |
| Tingkat penolakan palsu / replay / lokasi tidak wajar; tingkat lolos asli | Simulasi serangan | Evaluasi, Audit |
| Latensi deteksi non-responder; kurva respons | Replay | Evaluasi |
| Galat prakiraan baterai (MAE/CRPS) | Log baterai nyata ponsel tim | Evaluasi |
| Overhead daya per mode (Trek, Camp) | Ponsel nyata, ≥ 3 model | Evaluasi |
| **Waktu tak teramati per pendaki vs kepadatan jalur** | Simulasi | Evaluasi |
| **Waktu konvergensi camp vs jumlah orang** | Simulasi | Evaluasi |
| **Byte/jam per ponsel di camp (dengan & tanpa koordinator)** | Simulasi + ponsel nyata | Evaluasi |
| Throughput verifikasi tanda hadir | Benchmark | Evaluasi |

## 22. Skenario demo (ringkas)

T1 cek booking melewati larangan · T2 tanda hadir palsu & diputar ulang ditolak · T3 estafet antar 2–3 ponsel mode pesawat lalu unggah · T4 peringatan bersegel sampai ke ponsel offline, versi palsu ditolak · T5 replay Marapi 75 pendaki sintetis · T6 perubahan mode daya menggeser prakiraan baterai.
Detail di CLAUDE.md §10.4.

## 23. Glosarium

| Istilah | Arti |
|---|---|
| Tanda hadir (beacon) | Pesan 13 byte yang dipancarkan ponsel berisi ID samaran, waktu, posisi jalur, status, dan segel |
| Titipan (bundel) | Kumpulan tanda hadir orang lain yang dibawa sebuah ponsel |
| Kurir (data mule) | Pendaki yang membawa titipan turun ke tempat bersinyal |
| Koordinator camp | Ponsel yang sementara menjadi titik kumpul titipan di area camping, digilir tiap jam |
| Segel digital | Tanda tangan/autentikasi kriptografis yang membuktikan pesan asli |
| Zona resmi | Wilayah yang disebut rekomendasi resmi MAGMA, dipetakan bila polanya jelas |
| Keterpaparan | Peluang seseorang berada di zona resmi |
| Terlambat (overdue) | Tidak terdeteksi sesuai jadwal booking + margin |
| LIVE / SIMULASI | Data resmi apa adanya / skenario sintetis berlabel |

## 24. Keputusan desain (ringkas)

| Keputusan | Alasan |
|---|---|
| Tidak ada model prediksi gunung | Aturan lomba Bab 8.3; wewenang PVMBG |
| Mesh antarponsel, bukan satelit | Tanpa hardware tambahan & tanpa ketergantungan pihak ketiga |
| Model hanya di server | Hemat baterai pendaki |
| Prioritas SAR berbasis aturan transparan | SAR & juri harus tahu "kenapa" |
| Koordinator camp bergilir | Hindari ledakan koneksi & bagi beban baterai |
| Rentang, bukan titik | Jujur tentang ketidakpastian |
| Warna `official` eksklusif | Membedakan data resmi dari hasil GFC secara visual |
| Font self-host | Tanpa layanan pihak ketiga saat runtime; posko bisa offline |
| iOS di luar scope | Batasan advertising Bluetooth di iOS |

## 25. Pertanyaan terbuka

1. Apakah MAGMA menyediakan geometri zona resmi, atau hanya teks rekomendasi?
2. Titik/jadwal checkpoint apa yang realistis dari data booking untuk deteksi terlambat?
3. Ambang awal prioritas (§10) dan mode daya (§9) — validasi dengan simulasi dan, bila mungkin, masukan petugas SAR.
4. Kebijakan pendakian solo per gunung — sumber aturan per lokasi pilot.
5. Lisensi repo & hak ekonomi (Bab 9) — mempengaruhi apa yang dipublikasikan sebagai protokol terbuka.
