# ADR-0008 — Pengecualian aturan dependensi untuk `gfc-sim` dan `gfc-ffi`

Status: Diterima (2026-12-13)

## Konteks

CLAUDE.md §4.1 menetapkan:

```
gfc-ffi        ← gfc-protocol (+ bagian verifikasi gfc-trust)
gfc-sim        ← gfc-protocol, gfc-trust
```

Review PR #6 (Rafiqalha, 13 Des 2026) menemukan bahwa `crates/gfc-sim/Cargo.toml`
juga bergantung pada `gfc-ledger` dan `gfc-exposure`. Pemeriksaan semua crate
menemukan satu penyimpangan lain: `crates/gfc-ffi/Cargo.toml` bergantung pada
`gfc-ledger`. Keduanya sudah ada sebelum PR #6.

| Crate | Dependensi GFC sebenarnya | Dipakai untuk |
|---|---|---|
| `gfc-sim` | `gfc-protocol`, `gfc-trust`, `gfc-ledger`, `gfc-exposure` | Mengalirkan bundel sintetis lewat `PresenceLedger` (verifikasi, penolakan, tanda terima Merkle, `TrailLocator`) dan menghitung headcount zona sintetis |
| `gfc-ffi` | `gfc-protocol`, `gfc-trust`, `gfc-ledger` | `compute_bundle_digest` agar ponsel menandatangani hash batch yang persis sama dengan yang diverifikasi server |

## Keputusan

Kedua dependensi tambahan diterima.

- **`gfc-sim`** memang harus menjalankan jalur yang sama dengan server: tujuan
  simulator (CLAUDE.md §6.8, §10.3) adalah mengukur penolakan beacon palsu, replay,
  dan relay-jauh serta headcount. Menyalin logika ledger dan headcount ke dalam
  simulator akan membuat hasilnya tidak lagi membuktikan apa pun tentang kode
  yang dipakai server.
- **`gfc-ffi`** memakai satu fungsi murni dari `gfc-ledger`. Menduplikasinya di
  Kotlin atau di `gfc-ffi` membuka peluang dua definisi hash batch yang berbeda,
  sehingga tanda tangan relay ditolak server.

Yang tetap berlaku dari §4.1: tidak ada siklus (`gfc-ledger` dan `gfc-exposure`
tidak bergantung pada `gfc-sim` atau `gfc-ffi`), dan tidak ada crate di `crates/`
yang mengimpor apa pun dari `apps/web`.

## Konsekuensi

- §4.1 dibaca bersama ADR ini. Dependensi antar-crate GFC baru di luar daftar §4.1
  dan tabel di atas tetap butuh ADR.
- `gfc-ffi` ikut terkompilasi ulang bila `gfc-ledger` berubah; ukuran pustaka
  Android tidak terpengaruh berarti karena hanya fungsi yang dipakai yang ikut
  ditautkan.
