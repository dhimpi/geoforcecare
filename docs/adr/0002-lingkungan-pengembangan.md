# ADR-0002: Lingkungan pengembangan — Linux/WSL2 untuk stack penuh

- Status: **Diterima**
- Tanggal: 2026-12-09

## Konteks

- Transport inti ↔ layanan ML ditetapkan **Unix domain socket** (`GFC_ML_SOCKET`, CLAUDE.md §6.6).
  Tokio hanya menyediakan `UnixStream` di platform Unix, sehingga klien `gfc-rpc` tidak bisa memakai UDS
  di Windows native.
- `cargo-fuzz` membutuhkan toolchain nightly dan paling andal di Linux.
- Sebagian anggota tim memakai Windows (mis. mesin tempat kerangka ini dibangun).

## Keputusan

1. Stack penuh (`just dev`, `just demo`, fuzzing, server ML via UDS) dijalankan di **Linux atau WSL2**.
   Produksi juga Linux.
2. Di Windows native tetap didukung: build & test seluruh crate, `just check`, test ML (test UDS
   di-skip otomatis), build Android (`cargo-ndk`).
3. `gfc-rpc` mengompilasi stub gRPC di semua platform; fungsi koneksi UDS hanya ada di `cfg(unix)`.
   Tidak ada fallback TCP agar transport produksi tidak bercabang.
4. `justfile` memakai `bash`. Di Windows, jalankan `just` dari Git Bash (bawaan Git for Windows) atau WSL2.
5. `rust-toolchain.toml` memakai kanal `stable` (≥ 1.99) + target Android; rustup memasangnya otomatis.

## Konsekuensi

- Spike Hari 1 (kriteria UDS) wajib dilakukan di Linux/WSL2.
- CI berjalan di Ubuntu, sehingga jalur UDS selalu teruji di CI.
