# Keamanan GFC — lapisan & threat model

Ringkasan CLAUDE.md §13. Semua pengujian keamanan **hanya** terhadap kode GFC sendiri;
**tidak pernah** terhadap API MAGMA atau sistem PVMBG (tidak ada fuzzing, scanning, load test,
maupun uji penetrasi ke sana).

## 1. Lapisan

| Lapis | Isi | Lokasi |
|---|---|---|
| A. Protokol | Encrypt-then-MAC (AES-128 keystream + AES-CMAC dipotong 40 bit), pseudonim berotasi tiap 15 menit, jendela epoch | `crates/gfc-protocol`, `docs/PROTOCOL.md` |
| B. Akar kepercayaan | Kunci akar Ed25519 (target: file di luar repo, 0600; **saat ini** seed heksadesimal dari env, lihat ADR-0006; produksi: HSM + threshold 3-dari-5), kunci wilayah, kredensial perangkat ECDSA P-256 di Android Keystore, daftar pencabutan bernomor urut, log transparansi berantai hash | `crates/gfc-trust` |
| C. Transport & API | TLS 1.3 (`rustls`), autentikasi tanda tangan perangkat, unggahan idempoten (ID deterministik), tanda terima Merkle, rate limit per IP di semua route, batas body (256 KB untuk bundel), validasi semua input, token admin constant-time; RBAC dan 2FA admin: target, belum dibuat | `apps/web`, `crates/gfc-ledger` |
| D. Peringatan | `SignedAlert` Ed25519 atas encoding kanonik + TTL; teks resmi verbatim; ponsel menolak yang tidak valid/kedaluwarsa | `crates/gfc-trust`, `android/` |
| E. Privasi | Kepatuhan **UU No. 27 Tahun 2022 tentang Pelindungan Data Pribadi (UU PDP)**: NIK tidak masuk ledger (hanya `booking_token`); minimisasi data (lihat §1.1); enkripsi saat tersimpan; retensi terbatas (data perjalanan dihapus setelah periode retensi, sisakan agregat anonim); persetujuan saat booking; log akses; rencana DPIA | seluruh sistem |
| F. Kepatuhan lomba | Lihat `docs/COMPLIANCE.md` | — |

### 1.1 UU PDP — minimisasi dan pembatasan tujuan

GFC memproses data lokasi pendaki untuk keperluan kehadiran dan keselamatan (tujuan terbatas),
bukan untuk profil komersial. Sesuai asas minimisasi data UU PDP:

- **Identitas sensitif tidak disimpan.** NIK, nama lengkap, kontak, dan atribut identitas langsung
  pendaki **tidak** ditulis ke `presence_observations`, `presence_current`, fragmen EWS
  (`alert_fragments`), maupun `transparency_log`. Ledger hanya memuat `trip_id` pseudonim,
  `booking_token`, beacon terenkripsi, dan koordinat penerimaan relay.
- **Fragmen EWS bukan wadah data pribadi.** Payload EWS 77 byte hanya memuat header peringatan
  (versi, mode, kode gunung, `alert_ref`) dan tanda tangan Ed25519 — tidak ada identitas pendaki.
- **Log transparansi berisi bukti teknis.** `transparency_log` mencatat hash entri, ID teknis, dan
  metadata peristiwa; bukan data pribadi pendaki.
- **Retensi dan akses.** Data perjalanan dihapus setelah periode retensi; yang tersisa hanya agregat
  anonim. Akses ke data lokasi dibatasi dan dicatat untuk audit (target: RBAC + log akses; saat ini
  satu token admin dan `audit_log` append-only).

## 2. Threat model

| Ancaman | Mitigasi |
|---|---|
| Beacon palsu | MAC 40 bit + batas verifikasi gagal + deteksi anomali |
| Replay / relay dari lokasi lain | Jendela epoch (epoch penuh ikut MAC) + duplikat `(trip, epoch, menit)` di dalam satu bundel. Cek jarak GPS relay vs posisi klaim dan replay lintas bundel **belum aktif** di endpoint ingest (ADR-0006) |
| Peringatan palsu | Ed25519 + TTL; ponsel menolak yang tidak valid |
| Pelacakan pendaki | ID berotasi per 15 menit + payload terenkripsi |
| Farming kredit relay / akun bodong | Kredit hanya untuk observasi valid & pertama, terikat booking |
| Relay jahat membuang data | Spray-and-wait (multi-salinan) + batch bertanda tangan |
| Penyalahgunaan orang dalam | Log transparansi (append-only lewat trigger, tanpa cabang) + log audit. STH belum disimpan berkala (ADR-0006); RBAC: target |
| Kunci akar bocor | Offline/terpisah, threshold (produksi), prosedur rotasi |
| DoS ingest | Rate limit, batas body, verifikasi murah sebelum kerja mahal |
| Kredensial atau token MAGMA bocor | Hanya di `.env` (0600) dan state token (0600, di luar repo); gitleaks pada seluruh riwayat; pesan galat tanpa URL login; aturan tim §5.1; lapor panitia (KTK §2.7) |

## 3. Klaim keamanan beacon (yang boleh ditulis)

Peluang pemalsuan buta **2⁻⁴⁰ per percobaan**, **dengan** pembatasan verifikasi gagal dan cek
kewajaran di server. Beacon **tidak** diklaim "tidak bisa dipalsukan": MAC 40 bit sengaja pendek agar
paket muat 13 byte, sehingga keamanannya bergantung pada pembatasan percobaan.

Catatan desain yang perlu dipahami penguji:
- Pseudonim `pid` terlihat dalam cleartext dan berganti tiap epoch; pengamat pasif tidak bisa
  menautkan dua epoch tanpa `K_id`.
- Dalam satu epoch, keystream bergantung pada `(pid, epoch)` saja. Dua beacon dari trip yang sama dalam
  epoch yang sama memakai keystream yang sama, sehingga XOR keduanya membocorkan XOR plaintext
  (mis. perubahan `seg_no`/flag antar-menit). Ini konsekuensi format 13 byte yang diterima secara sadar;
  isi tetap tidak terbaca tanpa salah satu plaintext. Dicatat agar tidak diklaim lebih kuat dari ini.
- MAC menutup versi, pid, ciphertext, dan **epoch penuh 64 bit** (epoch tidak dikirim), sehingga beacon
  yang diputar ulang di epoch lain gagal diverifikasi.
- Perbandingan MAC memakai `subtle` (constant-time); material kunci memakai `zeroize`.

## 4. Pengujian

- Unit test + `proptest` (round-trip, flip 1 bit → ditolak, replay epoch lain → ditolak).
- Test vector emas `crates/gfc-protocol/tests/vectors.json` (dipakai juga oleh test Kotlin), diperiksa
  silang dengan implementasi referensi Python independen (`just protocol-xcheck`).
- `cargo-fuzz` pada decoder **milik sendiri** (`just fuzz`).
- Test negatif untuk setiap alasan penolakan (`bad_mac`, `replay`, `implausible`, `revoked`, `out_of_window`).
- `gitleaks` pada **seluruh riwayat** Git; audit dependensi (`just audit`) disimpan di `docs/audits/`.

## 5. Kredensial

- Tidak ada kunci, token, atau `.env` di repo maupun riwayatnya. `.env.example` hanya placeholder.
- Kunci akar & master perangkat dirujuk lewat **path** di luar repo; Secret Key MAGMA hanya di backend.
- Log memakai `tracing` tanpa kunci, token, booking token, atau koordinat presisi di level info.

### 5.1 Kredensial MAGMA bersama tim

Tim hanya punya **satu pasang** App ID + Secret Key (KTK §2.1), dan semua batasnya berlaku **per
kredensial, bukan per orang** ([ADR-0003](adr/0003-api-magma.md)):

- Login sukses maksimal 1×/jam. Login gagal maksimal 10×/jam; setelah itu login dengan Secret Key yang
  benar pun ditolak sampai `Retry-After` lewat.
- Kuota data `/api/v2` 60 permintaan/menit dan 5.000/hari dibagi seluruh tim, termasuk eksperimen dan
  contoh `fetch`.
- Token berlaku sampai kredensial berakhir (14 Des 2026 07.00 WIB, kecuali finalis), jadi cukup **satu
  login** untuk seluruh lomba.
- Guard login di `gfc-magma` hanya tahu login dari mesinnya sendiri; ia tidak bisa mencegah anggota lain
  login dari mesin lain.

Aturan tim:

1. **Satu pemegang login.** Hanya satu backend yang login dan menyimpan token di `MAGMA_TOKEN_STATE_PATH`
   (0600, di luar repo). Anggota lain tidak login sendiri.
2. Anggota lain memakai backend bersama itu bila sudah berjalan. Anggota yang menjalankan adapter sendiri
   butuh `.env` berisi kredensial tim **dan** salinan berkas token dari pemegang login; keduanya diserahkan
   langsung antaranggota (bukan di grup, issue, atau repo), berkas token ditaruh di
   `MAGMA_TOKEN_STATE_PATH` dengan izin 600, lalu salinan di media pengiriman dihapus. Dengan token yang
   masih berlaku, adapter tidak login.
3. Semua akses lewat adapter `gfc-magma`. Jangan login atau memanggil API lewat Postman, `curl`, atau skrip
   lain (CLAUDE.md §18): cara itu memakai jatah login dan kuota tanpa guard.
4. Di luar penyerahan pada butir 2, App ID, Secret Key, dan token tidak pernah ditempel di chat, issue,
   log, tangkapan layar, atau repo. Cek `.env` tanpa menampilkan nilainya:
   `grep -cE '^MAGMA_(APP_ID|SECRET_KEY)=.+' .env` (hasil `2` berarti keduanya terisi).
5. Login dijawab **429**: ada login lain dalam satu jam terakhir; minta token dari pemegang login, jangan
   mencoba lagi. Data dijawab **401**: token tidak berlaku (mungkin dicabut); hentikan dan kabari pemegang
   login, jangan login berulang.
6. `MAGMA_CACHE_DIR` (jawaban MAGMA terakhir) berada di luar repo dan hanya bisa ditulis proses backend
   (folder 0700, berkas 0600 di Unix): isinya dimuat lagi saat restart dan ditampilkan sebagai data MAGMA.
   Saat dimuat, berkas bermode lain, berkas untuk endpoint di luar dokumentasi, dan berkas yang namanya
   tidak cocok dengan isinya dilewati.
7. Backend `apps/web` hanya memanggil MAGMA bila `GFC_MAGMA_LIVE=true` (bawaan `false`); test dan
   pengembangan lokal tanpa itu memakai hub SIMULASI kosong, jadi tidak ada permintaan ke MAGMA.
6. Kredensial atau token terbuka ke publik atau hilang: segera lapor panitia lewat kanal resmi (KTK §2.7).
   Kredensial dicabut dan diganti sekali; terbuka untuk kedua kalinya dihitung pelanggaran (KTK §2.8–2.9).
   Setelah pengganti diterima, hapus berkas token lama.

## 6. Melaporkan masalah keamanan

Laporkan langsung ke tim (jangan membuka issue publik untuk kerentanan). Kontak: [ISI KONTAK TIM].

Kerentanan yang tidak sengaja ditemukan di API MAGMA atau sistem PVMBG dilaporkan **tertutup ke panitia**
lewat kanal resmi paling lambat 1×24 jam, tidak dimanfaatkan, dan tidak disebarkan (KTK §6).
