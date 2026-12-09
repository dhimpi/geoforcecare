# deploy/

Konfigurasi produksi/demo (dikerjakan Hari 4).

- `Caddyfile` — reverse proxy HTTPS (TLS otomatis) di depan `apps/web`. Templat, **belum diuji**.
- Compose produksi — menyusul setelah shell web diputuskan (`docs/adr/0001-web-shell.md`).

Menunggu klarifikasi panitia (CLAUDE.md §17 butir 2): apakah Cloudflare Tunnel/hosting tertentu
diizinkan, atau wajib alternatif open source (Caddy + VPS). Layanan proprietary tidak dipakai tanpa
izin tertulis panitia (CLAUDE.md §2.3).

Aturan: HTTPS wajib; kunci akar dan master perangkat dibaca dari path di luar repo
(`GFC_ROOT_SIGNING_KEY_PATH`, `GFC_DEVICE_MASTER_KEY_PATH`, permission 0600); tidak ada `.env` di repo.
