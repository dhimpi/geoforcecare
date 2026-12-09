# data/

Hanya **skrip** unduh/olah yang di-commit. File mentah berada di `data/raw/` dan cache di
`data/cache/` (keduanya gitignored). Lisensi setiap sumber dicatat di [`LICENSES.md`](LICENSES.md).

Rencana (CLAUDE.md §10.1):

| Data | Sumber | Olahan | Status |
|---|---|---|---|
| Jalur pendakian | OpenStreetMap (ODbL) | graf segmen ≤ 320 m, maks. 1024 segmen per gunung per versi (`seg_no` 10 bit) | belum |
| DEM | DEMNAS (BIG) **atau** Copernicus GLO-30 | lereng untuk model kecepatan Tobler | lisensi belum diverifikasi |
| Tile peta | OSM → PMTiles self-host | peta MapLibre di halaman Posko | belum |

Aturan:
- Graf jalur diberi nomor versi; `seg_no` di beacon selalu merujuk ke versi aktif milik gunung pada trip.
- Zona resmi berasal dari rekomendasi MAGMA (lihat `crates/gfc-exposure`), bukan dari folder ini.
- Jangan menyimpan data pribadi.

Migrasi dari folder lama `spatial-data/` (kosong).
