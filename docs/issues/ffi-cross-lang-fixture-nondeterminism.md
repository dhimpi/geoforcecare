# Isu: fixture `ffi_cross_lang_v1.json` berubah setiap test

**Status:** terbuka, tidak diperbaiki (di luar scope PR endpoint LIVE).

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
