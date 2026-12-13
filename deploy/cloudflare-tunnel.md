# Demo daring lewat Cloudflare Tunnel

Keputusan: [ADR-0009](../docs/adr/0009-demo-daring-cloudflare-tunnel.md), sesuai arahan panitia 13 Des 2026.

Web berjalan di mesin pemegang token MAGMA, dan `cloudflared` meneruskan HTTPS dari Cloudflare ke
`127.0.0.1:8000`. Tidak ada port yang dibuka ke internet.

1. **Pasang `cloudflared`** dari rilis resmi <https://github.com/cloudflare/cloudflared/releases>,
   lalu cocokkan SHA-256-nya dengan yang tertulis di catatan rilis.
2. **Build produksi** di `apps/web`: `cargo build --release`, lalu `npm ci && npm run build`.
   Variabel `VITE_*` (tautan APK) dibaca saat build, jadi isi dulu di `.env`.
3. **`apps/web/.env`** (izin 0600, tidak pernah di-commit):
   - `APP_ENV=production` dan `APP_DEBUG=false`;
   - `APP_URL=https://<alamat tunnel>`, karena di produksi framework hanya melayani host yang tertulis
     di `APP_URL`;
   - `GFC_ROOT_SEED`, `GFC_REGION_SEED`, `GFC_RECEIPT_SEED` (masing-masing 64 karakter hex) dan
     `GFC_ADMIN_TOKEN`, dibuat acak; nilai uji repo ditolak di luar `APP_ENV=testing`;
   - `GFC_MAGMA_LIVE=true` **hanya di satu mesin** (batas login MAGMA 1×/jam), dengan
     `MAGMA_TOKEN_STATE_PATH` dan `MAGMA_CACHE_DIR` terisi.
4. **Database:** `docker compose up -d db` dari root repo.
5. **Quick tunnel tanpa domain** (alamat acak `*.trycloudflare.com`, tanpa akun):
   ```bash
   cloudflared tunnel --no-autoupdate --url http://127.0.0.1:8000
   ```
   Salin alamat `https://….trycloudflare.com` dari lognya ke `APP_URL`. Alamat ini berganti setiap
   `cloudflared` dijalankan ulang.
6. **Jalankan web** dari `apps/web`:
   ```bash
   ./target/release/backend-rust migrate --force
   GFC_TRUSTED_PROXIES=127.0.0.1,::1 ./target/release/backend-rust serve --port 8000
   ```
   `GFC_TRUSTED_PROXIES` (dibaca `apps/web/src/app.rs` sejak PR #8) membuat web memercayai
   `X-Forwarded-For` hanya dari `cloudflared` di loopback, sehingga setiap pengunjung mendapat kuota
   rate limit sendiri. Tanpa variabel ini, semua pengunjung berbagi satu kuota. Isi di perintah seperti
   di atas, **bukan di `.env`**: framework baru mengekspor `.env` ke environment proses setelah
   middleware dikonfigurasi, jadi nilai dari `.env` tidak terbaca di sana.
7. **Dengan domain sendiri (menyusul):** pakai named tunnel (`cloudflared tunnel login`,
   `cloudflared tunnel create`, `cloudflared tunnel route dns`), lalu ganti `APP_URL` ke domain itu.

Jalankan `cloudflared` dan server di terminal yang tetap terbuka (misalnya `tmux` atau tab terminal
sendiri). Keduanya berhenti bila terminalnya ditutup, dan demo ikut mati.

Ponsel tidak perlu APK baru: QR aktivasi dari konsol operator membawa `api_base_url` = alamat yang
sedang dibuka di browser.
