# Architecture Decision Records (ADR)

Satu file per keputusan, bernomor urut, format: konteks → keputusan → konsekuensi.
Status: Diusulkan · Diterima · Digantikan oleh ADR-xxxx.

| ADR | Judul | Status |
|---|---|---|
| [0001](0001-web-shell.md) | Kulit web: Laravel Rust vs Axum murni | Diusulkan (menunggu spike Hari 1) |
| [0002](0002-lingkungan-pengembangan.md) | Lingkungan pengembangan: Linux/WSL2 untuk stack penuh | Diterima |

## Pertanyaan terbuka (CLAUDE.md §17) — jawaban dicatat sebagai ADR baru

1. Ruang lingkup pengalihan hak ekonomi (Bab 9) dan lisensi repo. *(jangan buat `LICENSE` sebelum ini terjawab)*
2. Apakah Cloudflare Tunnel/hosting tertentu diizinkan, atau wajib alternatif open source (Caddy + VPS).
3. Endpoint, kuota, dan format resmi API MAGMA; apakah ada data zona KRB/geometri resmi atau hanya teks rekomendasi.
4. Apakah analisis riset di luar aplikasi (notebook) tentang data aktivitas gunung diperbolehkan — default: **tidak** dimasukkan ke aplikasi.
5. Jam pasti batas penyerahan dan format video.

Keputusan lain yang wajib ADR: pilihan DEM (DEMNAS vs Copernicus GLO-30), format kanonik `SignedAlert`.
