# ADR-0007 — Satu dashboard operator, dua APK, tanpa RBAC selama lomba

Status: Diterima (2026-12-13)

## Konteks

CLAUDE.md §7.3 menyebut halaman web memakai "Sesi + RBAC". Untuk lomba, pengguna
GFC dipisah lebih sederhana:

- **Pendaki** dan **masyarakat KRB** memakai aplikasi Android yang berbeda, bukan
  web. Pemisahan peran mereka sudah terjadi di tingkat aplikasi.
- **BPBD** dan **basecamp pendakian** membutuhkan data yang sama (headcount,
  peringatan, perangkat, booking); yang berbeda hanya urutan dan fokus tampilan.
- APK perlu bisa diunduh umum tanpa toko aplikasi.

## Keputusan

1. **Satu dashboard operator untuk BPBD dan basecamp.** Dropdown "BPBD / Basecamp
   Pendakian" di `AppLayout.tsx` hanya memilih tampilan (ruang kerja); ia bukan
   kontrol akses. Pilihan disimpan di `localStorage` browser.
2. **Tanpa RBAC selama lomba.** Semua aksi yang mengubah data (daftar trip dan buat
   QR, aktivasi KRB, terbitkan alert, terbitkan revokasi, riwayat baterai dari
   ledger) tetap diautentikasi di server dengan token operator
   (`Authorization: Bearer`), sesuai aturan lomba "tidak ada fungsi admin tanpa
   autentikasi" (CLAUDE.md §2.3). Token hanya disimpan di `sessionStorage` dan
   tidak pernah masuk QR. Halaman yang dapat dibuka tanpa token hanya menampilkan
   data agregat (headcount) dan data MAGMA apa adanya.
3. **Dua APK terpisah:** `id.geoforcecare.hiker` (Pendaki: beacon, unggah bundel,
   EWS) dan `id.geoforcecare.krb` (Masyarakat KRB: penerima EWS dan relay, tanpa
   trip). QR aktivasi membawa `kind`; aplikasi menolak QR milik varian lain.
4. **Distribusi lewat GitHub Releases.** Halaman unduh publik (`Welcome`) menautkan
   ke aset `.apk` di release (`VITE_APK_HIKER_URL`, `VITE_APK_KRB_URL`). Build saat
   ini adalah build **debug**, bukan rilis toko aplikasi, dan diberi label begitu.

## Konsekuensi

- Satu token operator (`GFC_ADMIN_TOKEN`) berlaku untuk semua aksi operator; lihat
  batasnya di ADR-0006 §"Token operator tunggal".
- Release yang ditautkan harus dibangun dari commit yang sama dengan kode yang
  diserahkan, dan catatan rilisnya memuat SHA-256 tiap APK agar pengunduh dapat
  memeriksa keaslian file.
- Setelah lomba: kredensial per operator (tabel `operators` di branch
  `dhimpi/unified-booking`), sesi login, dan RBAC bila BPBD dan basecamp memang
  membutuhkan hak berbeda.
