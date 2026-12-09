# Benchmark terukur

Aturan (CLAUDE.md §0, §18): hanya angka hasil pengukuran yang bisa diulang. Setiap entri mencatat
perintah, mesin, toolchain, dan tanggal. Angka yang belum diukur ditulis "[BELUM DIUKUR]".

## gfc-protocol — operasi beacon (criterion)

- Perintah: `just bench` (= `cargo bench -p gfc-protocol`, profil `bench`/release, `benches/beacon.rs`)
- Tanggal: 2026-12-09 (UTC), basis commit `c63383d` + perubahan fondasi yang belum di-commit
- Mesin: laptop AMD Ryzen 7 7435HS (16 thread logis), RAM 15,8 GB, Windows 11 Home 10.0.26300,
  daya/termal laptop tidak dikendalikan
- Toolchain: rustc 1.100.1 (x86_64-pc-windows-msvc); crate `aes` 0.9.4 dengan deteksi AES-NI saat runtime
- Satu thread, satu beacon per iterasi; nilai = estimasi titik criterion dengan interval [bawah, atas]

| Operasi | Waktu per operasi | Throughput (1 core) |
|---|---|---|
| `encode` | 165,9 ns [165,0 – 167,2] | ≈ 6,0 juta beacon/s |
| `decode_verify` (beacon valid) | 167,1 ns [166,7 – 167,6] | ≈ 6,0 juta beacon/s |
| `decode_verify` (MAC salah) | 140,3 ns [139,7 – 140,9] | ≈ 7,1 juta beacon/s |
| `pseudonym` | 29,9 ns [29,8 – 30,1] | ≈ 33 juta/s |
| `derive_trip_keys` (2× HKDF-SHA256 berantai) | 1,379 µs [1,373 – 1,386] | ≈ 725 ribu/s |
| `observation_id` (SHA-256) | 44,2 ns [44,1 – 44,3] | ≈ 22,6 juta/s |

Catatan pembacaan:
- Ini biaya kriptografi murni per beacon, **bukan** throughput end-to-end endpoint ingest (I/O jaringan,
  database, tabel `pid → trip`, dan cek kewajaran belum termasuk) — yang itu [BELUM DIUKUR].
- Tabel `pid → (trip, epoch)` membutuhkan satu `pseudonym` per trip aktif per epoch dalam jendela ± 1.
- Ulangi di mesin server demo (Linux) sebelum dikutip di presentasi.

## Metrik lain (CLAUDE.md §10.3)

| Metrik | Nilai |
|---|---|
| Throughput endpoint ingest end-to-end | [BELUM DIUKUR] |
| Overhead daya per mode duty-cycle (≥ 3 model ponsel) | [BELUM DIUKUR] |
| Galat prakiraan baterai (MAE/CRPS) | [BELUM DIUKUR] |
| Metrik replay `marapi-2023` | lihat `scenarios/marapi-2023/README.md` — [BELUM DIUKUR] |
