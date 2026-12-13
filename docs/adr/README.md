# Architecture Decision Records (ADR)

Satu file per keputusan, bernomor urut, format: konteks → keputusan → konsekuensi.
Status: Diusulkan · Diterima · Digantikan oleh ADR-xxxx.

| ADR | Judul | Status |
|---|---|---|
| [0001](0001-web-shell.md) | Kulit web: Laravel Rust vs Axum murni | Diusulkan (menunggu spike Hari 1) |
| [0002](0002-lingkungan-pengembangan.md) | Lingkungan pengembangan: Linux/WSL2 untuk stack penuh | Diterima |
| [0003](0003-api-magma.md) | API MAGMA: sumber resmi, autentikasi, kuota, konsekuensi desain | Diterima |
| [0004](0004-pemakaian-magma.md) | Pemakaian data MAGMA: endpoint per fitur dan hubungannya dengan model | Diterima (ada butir terbuka) |
| [0005](0005-ews-compact-payload.md) | Payload EWS ringkas 77 byte: header 13 byte + tanda tangan Ed25519 | Diterima |
| [0006](0006-batas-keamanan-sprint.md) | Batas keamanan yang diterima selama sprint (cek relay-jauh, STH, kunci dari env, token operator tunggal) | Diterima |
| [0007](0007-dashboard-operator-dan-dua-apk.md) | Satu dashboard operator BPBD/Basecamp, dua APK, tanpa RBAC selama lomba | Diterima |
| [0008](0008-dependensi-sim-dan-ffi.md) | Pengecualian aturan dependensi §4.1 untuk `gfc-sim` dan `gfc-ffi` | Diterima |
| [0009](0009-demo-daring-cloudflare-tunnel.md) | Demo daring lewat Cloudflare Tunnel dari mesin pemegang token MAGMA | Diterima |

## Pertanyaan terbuka (CLAUDE.md §17) — jawaban dicatat sebagai ADR baru

1. Ruang lingkup pengalihan hak ekonomi (PK §9) dan lisensi repo. *(jangan buat `LICENSE` sebelum ini terjawab)*
2. ~~Apakah Cloudflare Tunnel/hosting tertentu diizinkan, atau wajib alternatif open source (Caddy + VPS).~~
   **Terjawab di [ADR-0009](0009-demo-daring-cloudflare-tunnel.md):** panitia mengarahkan Cloudflare Tunnel di komputer
   sendiri (13 Des 2026).
3. ~~Endpoint, kuota, dan format resmi API MAGMA; apakah ada data zona KRB/geometri resmi atau hanya teks rekomendasi.~~
   **Terjawab di [ADR-0003](0003-api-magma.md):** endpoint & kuota resmi tercatat; KRB gunung api tersedia sebagai
   lookup per koordinat (bukan poligon mentah); nama layer WMS hanya lewat kanal resmi. Geometri zona letusan
   tersedia sebagai polygon di CAP VEN ([ADR-0004](0004-pemakaian-magma.md)).
4. Apakah analisis riset di luar aplikasi (notebook) tentang data aktivitas gunung diperbolehkan — default: **tidak** dimasukkan ke aplikasi.
5. Jam pasti batas penyerahan dan format video. *(Sebagian: kredensial API berakhir 14 Des 2026 07.00 WIB — ADR-0003.)*

Keputusan lain yang wajib ADR: pilihan DEM (DEMNAS vs Copernicus GLO-30), format kanonik `SignedAlert`.
