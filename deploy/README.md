# deploy/

Menjalankan server GFC lengkap di Docker: PostgreSQL/PostGIS, layanan ML (Chronos-2, gRPC di
Unix socket), dan server web (`apps/web`). Caddy (HTTPS) opsional.

| Berkas | Isi |
|---|---|
| `compose.yml` | Stack server: `db`, `ml`, `migrate` (sekali jalan), `web`, `caddy` (profil `https`) |
| `docker/web.Dockerfile` | Aset frontend (Node) → biner rilis (Rust) → runtime Debian slim |
| `docker/ml.Dockerfile` | Python 3.12 + uv, PyTorch CPU sesuai `ml/uv.lock`, stub gRPC dari `proto/` |
| `.env.example` | Template variabel; salinannya `deploy/.env` gitignored |
| `Caddyfile` | Reverse proxy HTTPS di depan `web` |
| `smoke.sh` | Uji halaman dan endpoint yang dipakai frontend |
| `cloudflare-tunnel.md` | Demo daring lewat Cloudflare Tunnel dari mesin pemegang token MAGMA ([ADR-0009](../docs/adr/0009-demo-daring-cloudflare-tunnel.md)) |

`docker-compose.yml` di akar repo tetap hanya untuk DB dev lokal. Nama proyek, volume, dan
jaringannya berbeda, jadi keduanya bisa jalan bersamaan.

## Syarat server

- Linux x86_64 dengan Docker Engine + Compose v2, dan user yang boleh memakai Docker
  (grup `docker` atau `sudo`).
- Disk kosong ±12 GB untuk build pertama (toolchain Rust, PyTorch CPU, bobot model 478 MB).
- RAM ±4 GB; layanan ML memakai ±0,9 GB RSS (diukur 13 Des, `ml/README.md`).
- Internet keluar: GitHub/crates.io/npm/PyPI/PyTorch saat build, Hugging Face saat start pertama ML.

## Menjalankan

```bash
git clone https://github.com/dhimpi/geoforcecare.git && cd geoforcecare
cp deploy/.env.example deploy/.env && chmod 600 deploy/.env
# isi deploy/.env (petunjuk membuat nilai acak ada di file itu)
docker compose -f deploy/compose.yml --env-file deploy/.env up -d --build
docker compose -f deploy/compose.yml --env-file deploy/.env ps
bash deploy/smoke.sh http://localhost:8000
```

Urutan start: `db` sehat → `migrate` (`gfc-web migrate --force`) selesai → `web`. `ml` mengunduh
bobot Chronos-2 sekali ke volume `ml-models`; sampai selesai, prakiraan baterai memakai
`linear-fallback` dan `/api/v1/gfc/ml/health` melaporkan model belum siap.

Web hanya dibuka di `127.0.0.1:${GFC_WEB_PORT}`. Dari laptop, pakai tunnel SSH:

```bash
ssh -L 8000:127.0.0.1:8000 user@server   # lalu buka http://localhost:8000
```

## HTTPS dengan Caddy (profil `https`)

Butuh domain yang mengarah ke server dan port 80/443 yang bebas.

```bash
# di deploy/.env: GFC_DOMAIN=demo.example.org dan APP_URL=https://demo.example.org
docker compose -f deploy/compose.yml --env-file deploy/.env --profile https up -d
```

Caddy memakai IP tetap `172.31.250.10` di jaringan `edge`, dan hanya alamat itu yang dipercaya
web untuk `X-Forwarded-For` (`GFC_TRUSTED_PROXIES`), supaya rate limit per IP melihat klien
yang sebenarnya.

## Aturan yang dijaga

- Rahasia hanya di `deploy/.env` (0600) pada server; `.dockerignore` mencegah `.env`, kunci, dan
  `target/` masuk ke image.
- `db` tidak membuka port ke host; jaringan `internal` tanpa akses keluar.
- Web dan ML berjalan sebagai UID 10001 yang sama, karena socket ML dibuat 0600.
- `GFC_MAGMA_LIVE=true` hanya di SATU mesin tim (login MAGMA maks 1×/jam, ADR-0004). Panggilan
  MAGMA hanya lewat adapter `gfc-magma` di backend.
- Mode LIVE/SIMULASI berasal dari `GFC_OPERATING_MODE`, bukan dari request.
- Semua image dasar open source: `postgis/postgis`, `caddy`, `node`, `rust`, `debian`, `python`,
  `ghcr.io/astral-sh/uv` (dicatat di `docs/THIRD_PARTY.md`).

## Perintah berguna

```bash
docker compose -f deploy/compose.yml --env-file deploy/.env logs -f web ml
docker compose -f deploy/compose.yml --env-file deploy/.env exec web /app/gfc-web --help
docker compose -f deploy/compose.yml --env-file deploy/.env down        # volume tetap ada
```
