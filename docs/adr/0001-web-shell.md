# ADR-0001: Kulit web — Laravel Rust vs Axum murni

- Status: **Diusulkan** (diputuskan setelah spike Hari 1, maks. 2 jam)
- Tanggal: 2026-12-09

## Konteks

Laravel Rust berstatus beta publik sejak 1 Des 2026 (Rust ≥ 1.99, Axum + Tokio, default Inertia +
React + TypeScript, Reverb, migrasi dikompilasi ke binary, `[lib]` wajib bernama `app`). Rilis < 1.0
bisa breaking, dan dokumentasinya tidak menyebut PostGIS maupun dukungan Cargo workspace. Karena itu
logika inti ditempatkan di `crates/` dan `apps/web` hanya kulit tipis yang dikecualikan dari workspace.

## Kriteria lulus spike (CLAUDE.md §7.2)

- [ ] `laravel dev` jalan, halaman Inertia React tampil.
- [ ] Path dependency ke `crates/gfc-protocol` terkompilasi dan dipanggil dari handler.
- [ ] Query PostGIS lewat SQL mentah (`ST_DWithin`/`ST_Intersects`) berhasil dari handler.
- [ ] Panggilan `gfc-rpc` ke layanan ML lewat Unix socket berhasil.

## Keputusan

*Diisi setelah spike.* Gagal salah satu kriteria → kulit Axum murni di `apps/web-axum` dengan React +
Vite terpisah; logika inti tidak berubah.

## Konsekuensi

*Diisi setelah spike.*
