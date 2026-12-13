# Isu: fixture `ffi_cross_lang_v1.json` berubah setiap test

**Status:** selesai (dicek 2026-12-13 pada `master` `15126f3`).

Usulan 1 dan 2 sudah diterapkan di `crates/gfc-ffi/tests/cross_lang_vectors.rs`:
test `ffi_cross_language_vectors_verify_read_only` hanya membaca dan memverifikasi
fixture, sedangkan pembangkitnya (`generate_cross_language_ffi_vectors`) diberi
`#[ignore]` dan hanya jalan bila dipanggil eksplisit dengan `--ignored`. Setelah
`cargo test --workspace` (177 lulus, 2 diabaikan), `git status` tidak menunjukkan
perubahan pada `ffi_cross_lang_v1.json`. Usulan 3 (kunci P-256 dari seed tetap)
tidak diperlukan lagi karena fixture tidak ditulis ulang saat test.

## Gejala

`cargo test --workspace` mengubah
`crates/gfc-ffi/tests/vectors/ffi_cross_lang_v1.json` di working tree walaupun
kode tidak berubah.

## Penyebab

Test `apps/web` tidak terlibat. Penulisnya adalah test Rust murni:

- `crates/gfc-ffi/tests/cross_lang_vectors.rs` membuat kunci P-256 acak dengan
  `P256TestSigner::generate()` (baris 39).
- Kunci acak itu masuk ke `device_cert_json` dan `der_signature_hex` pada
  dokumen vektor.
- Test menulis dokumen itu ke file dengan `std::fs::write` (baris 216). File
  lama hanya diperiksa `beacon_hex`-nya (baris 209–215), lalu ditimpa.

Akibatnya isi file berbeda setiap run, tetapi test tidak pernah gagal — hanya
mengotori `git status`.

## Usulan

1. Test hanya **membaca** fixture dan memverifikasi nilainya; jangan menulis
   file saat test berjalan.
2. Pembangkitan fixture lewat perintah eksplisit, misalnya contoh biner
   `generate-vectors` (`--out <path>`) atau resep `just ffi-vectors`, yang
   dijalankan hanya saat kontrak vektor berubah.
3. Bila fixture memang harus deterministik, pin kunci P-256 ke seed tetap
   (bukan `generate()`).
