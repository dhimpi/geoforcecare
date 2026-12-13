# ADR-0006 — Batas keamanan yang diterima selama sprint

Status: Diterima (2026-12-13)

## Konteks

Review PR #1 (Rafiqalha, 12 Des 2026) menemukan tiga hal yang tidak sesuai dengan
yang diklaim dokumen atau CLAUDE.md, dan tidak sempat diperbaiki sebelum batas
penyerahan (14 Des 2026):

- **Temuan #5.** Endpoint ingest memakai `NoopTrailLocator`, sehingga titik klaim
  beacon jatuh ke GPS relay sendiri dan jarak relay-vs-klaim selalu 0.
  `PresenceLedger` dibuat per request, sehingga deteksi replay `(trip, epoch,
  minute)` dan cek kecepatan hanya berlaku di dalam satu bundel.
- **Temuan #11.** `GET /api/v1/gfc/audit/log` menandatangani *signed tree head*
  (STH) baru di setiap panggilan dan tidak menyimpannya. `chain_valid` hanya
  membuktikan rantai konsisten dengan dirinya sendiri; rantai yang ditulis ulang
  seluruhnya setelah entri yang diubah tetap terlihat valid.
- **Temuan #13.** Kunci akar, wilayah, dan tanda terima dibaca dari variabel env
  berisi seed heksadesimal (`GFC_ROOT_SEED`, `GFC_REGION_SEED`,
  `GFC_RECEIPT_SEED`), bukan dari file 0600 di luar repo
  (`GFC_ROOT_SIGNING_KEY_PATH`, CLAUDE.md §5 dan §6.2). Seed di `config` tidak
  di-`zeroize`.

## Keputusan

Ketiganya diterima sebagai batas yang **dicatat**, bukan diklaim:

1. Dokumen (`SECURITY.md`, `PROTOCOL.md`, laporan) tidak lagi mengklaim cek jarak
   relay dan deteksi replay lintas bundel sebagai fitur aktif. Skenario demo T2
   hanya memperagakan beacon palsu (MAC salah) dan replay di dalam bundel; mode
   `--inject-relay-far` tidak didemokan sebagai "ditolak".
2. Halaman Audit menyebut STH sebagai bukti konsistensi saat diminta, bukan bukti
   bahwa riwayat tidak ditulis ulang. `audit/log` diberi rate limit paling ketat
   (30/menit) karena menandatangani di jalur request publik.
3. Seed dari env tetap dipakai untuk lomba, dengan pagar yang sudah ada: boot
   ditolak bila seed kosong di luar `APP_ENV=testing`, nilai uji dari repo ditolak,
   pesan galat tidak pernah memuat nilainya, dan `.env` tidak pernah di-commit
   (gitleaks pada seluruh riwayat).

## Konsekuensi dan langkah lanjut

- Cek jarak: ganti `NoopTrailLocator` dengan lokasi dari graf jalur (atau kawah
  untuk zona), dan periksa duplikat serta kecepatan terhadap `presence_current`
  di DB, bukan hanya di dalam bundel.
- STH: terbitkan berkala oleh satu proses, simpan di tabel append-only, dan
  verifikasi rantai terhadap STH sebelumnya (konsistensi prefiks).
- Kunci: pindah ke `Ed25519Signer::from_key_file` dengan path di luar repo
  (permission 0600), bungkus seed dengan `zeroize`; produksi memakai HSM dan
  threshold 3-dari-5 (SECURITY.md lapis B).
- Selama langkah ini belum selesai, klaim di dokumen dan demo mengikuti keputusan
  di atas.

## Token operator tunggal (ditambahkan 2026-12-13)

Semua aksi operator memakai satu `GFC_ADMIN_TOKEN` (ADR-0007): daftar trip dan
QR, aktivasi warga KRB, penerbitan alert LIVE/SIMULASI, revokasi, dan riwayat
baterai dari ledger. Aktivasi warga KRB mengharuskan operator mengetik token itu
di ponsel warga (tidak disimpan di ponsel; hanya dikirim saat aktivasi).

Diterima untuk lomba dengan pagar berikut: token dibandingkan constant-time di
server, tidak pernah masuk QR atau log, hanya disimpan di `sessionStorage`
dashboard, tidak boleh terlihat di rekaman video demo, dan diganti setelah demo.
Langkah lanjut: kredensial per operator dengan cakupan terpisah (aktivasi tidak
boleh menerbitkan alert), memakai tabel `operators` dari branch
`dhimpi/unified-booking`.
