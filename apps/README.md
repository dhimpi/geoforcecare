# apps/

`apps/web` adalah kulit tipis web (Laravel Rust, beta) di atas crate inti. Proyek ini **sengaja
belum dibuat**: ia dibangkitkan oleh Laravel CLI pada spike Hari 1 (CLAUDE.md §7.1–7.2), dan API
framework hanya boleh dipakai setelah membaca dokumentasi Markdown bawaan framework serta
`.agents/skills` di proyek hasil generate.

Langkah (Hari 1):
1. Instal Laravel CLI sesuai dokumentasi resmi Laravel Rust (Rust ≥ 1.99, Node.js, Git).
2. Dari folder `apps/`, buat aplikasi Rust bernama `web`; biarkan `[lib] name = "app"`.
3. Pastikan `apps/web` tetap di luar workspace root (`exclude` di `Cargo.toml` root) dan periksa
   `apps/web/.cargo/config.toml` agar direktori build tidak bentrok dengan `target/` root.
4. Tambah path dependency ke `../../crates/gfc-*`.
5. Uji kriteria lulus spike (§7.2). Gagal salah satu → kulit Axum murni di `apps/web-axum`.
   Catat keputusan di `docs/adr/0001-web-shell.md`.
