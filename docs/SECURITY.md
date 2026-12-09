# Keamanan GFC — lapisan & threat model

Ringkasan CLAUDE.md §13. Semua pengujian keamanan **hanya** terhadap kode GFC sendiri;
**tidak pernah** terhadap API MAGMA atau sistem PVMBG (tidak ada fuzzing, scanning, load test,
maupun uji penetrasi ke sana).

## 1. Lapisan

| Lapis | Isi | Lokasi |
|---|---|---|
| A. Protokol | Encrypt-then-MAC (AES-128 keystream + AES-CMAC dipotong 40 bit), pseudonim berotasi tiap 15 menit, jendela epoch | `crates/gfc-protocol`, `docs/PROTOCOL.md` |
| B. Akar kepercayaan | Kunci akar Ed25519 (file di luar repo, 0600; produksi: HSM + threshold 3-dari-5), kunci wilayah, kredensial perangkat ECDSA P-256 di Android Keystore, daftar pencabutan bernomor urut, log transparansi berantai hash | `crates/gfc-trust` |
| C. Transport & API | TLS 1.3 (`rustls`), autentikasi tanda tangan perangkat, unggahan idempoten (ID deterministik), tanda terima Merkle, rate limit per perangkat & IP, batas body (256 KB untuk bundel), validasi semua input, RBAC, 2FA admin | `apps/web`, `crates/gfc-ledger` |
| D. Peringatan | `SignedAlert` Ed25519 atas encoding kanonik + TTL; teks resmi verbatim; ponsel menolak yang tidak valid/kedaluwarsa | `crates/gfc-trust`, `android/` |
| E. Privasi | NIK tidak masuk ledger (hanya `booking_token`); enkripsi saat tersimpan; retensi terbatas (data perjalanan dihapus setelah periode retensi, sisakan agregat anonim); persetujuan saat booking; log akses; rencana DPIA | seluruh sistem |
| F. Kepatuhan lomba | Lihat `docs/COMPLIANCE.md` | — |

## 2. Threat model

| Ancaman | Mitigasi |
|---|---|
| Beacon palsu | MAC 40 bit + batas verifikasi gagal + deteksi anomali |
| Replay / relay dari lokasi lain | Jendela epoch (epoch penuh ikut MAC) + cek jarak GPS relay vs posisi klaim |
| Peringatan palsu | Ed25519 + TTL; ponsel menolak yang tidak valid |
| Pelacakan pendaki | ID berotasi per 15 menit + payload terenkripsi |
| Farming kredit relay / akun bodong | Kredit hanya untuk observasi valid & pertama, terikat booking |
| Relay jahat membuang data | Spray-and-wait (multi-salinan) + batch bertanda tangan |
| Penyalahgunaan orang dalam | Log transparansi + RBAC + log akses |
| Kunci akar bocor | Offline/terpisah, threshold (produksi), prosedur rotasi |
| DoS ingest | Rate limit, batas body, verifikasi murah sebelum kerja mahal |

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

## 6. Melaporkan masalah keamanan

Laporkan langsung ke tim (jangan membuka issue publik untuk kerentanan). Kontak: [ISI KONTAK TIM].
