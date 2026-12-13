# ADR-0009: Demo daring lewat Cloudflare Tunnel

- Status: **Diterima**
- Tanggal: 2026-12-13
- Menjawab pertanyaan terbuka no. 2 di [README ADR](README.md) (CLAUDE.md §17).

## Konteks

- KTK §7.1: aplikasi yang didemokan secara daring wajib HTTPS. CLAUDE.md §2.3 (KTK §10.5–10.6): layanan
  proprietary, termasuk tunnel, hanya boleh dipakai dengan izin tertulis panitia atau bila ada alternatif
  open source.
- Pada 13 Des 2026 panitia menyampaikan arahan, yang diteruskan ke tim oleh Rafiqalha: "Bagi yang mencari
  cara deploy aplikasi web, bisa beli domain murah lalu pasang cloudflare tunnel di komputer sendiri.
  Seharusnya tidak sampai 50 ribu."
- Kredensial dan token MAGMA hanya ada di satu mesin tim, dan login dibatasi 1×/jam
  ([ADR-0003](0003-api-magma.md)). Karena itu hanya satu instance yang boleh mem-polling MAGMA.

## Keputusan

1. Demo daring memakai Cloudflare Tunnel dari mesin pemegang token MAGMA, sesuai arahan panitia. Tidak ada
   port yang dibuka ke internet: `cloudflared` meneruskan HTTPS ke `127.0.0.1:8000`.
2. Selama domain tim belum ada, dipakai *quick tunnel* (`cloudflared tunnel --url …`) dengan alamat acak
   `*.trycloudflare.com`, tanpa akun Cloudflare. Setelah domain dibeli, diganti named tunnel dengan
   domain itu.
3. `apps/web` berjalan dari build release dengan `APP_ENV=production`, `APP_DEBUG=false`, seed dan token
   admin acak yang baru, dan `APP_URL` = alamat tunnel. Di produksi, framework hanya melayani host yang
   tertulis di `APP_URL`.
4. Hanya instance ini yang mem-polling MAGMA (`GFC_MAGMA_LIVE=true`). Instance ini memakai ulang token
   tersimpan dan mengisi `MAGMA_CACHE_DIR`, supaya setelah kredensial berakhir (14 Des 07.00 WIB) data
   terakhir tetap tampil dengan label "mungkin tidak terkini".
5. Langkah teknisnya ada di [deploy/cloudflare-tunnel.md](../../deploy/cloudflare-tunnel.md).

## Verifikasi (13 Des 2026, 15.00 WIB)

Lewat quick tunnel ke build release `apps/web`:
- `GET /` dan aset `/build/assets/*.js` menjawab 200 lewat HTTPS;
- akses `http://` dialihkan 301 ke `https://` oleh Cloudflare;
- `GET /api/v1/gfc/live/status` menjawab 200 dengan `mode` LIVE, `source` "MAGMA Indonesia, PVMBG",
  penyangkalan "Bukan kanal peringatan resmi PVMBG", `fetched_at`, `stale` false, dan 69 gunung.

## Konsekuensi

- Cloudflare dicatat sebagai layanan proprietary di [THIRD_PARTY](../THIRD_PARTY.md) atas dasar arahan
  panitia. Klien `cloudflared` 2026.12.0 (Apache-2.0) diunduh dari rilis resmi dan dicocokkan SHA-256-nya.
- Alamat quick tunnel berganti setiap `cloudflared` dijalankan ulang, dan quick tunnel tidak punya jaminan
  uptime. Setiap kali alamat berganti, `APP_URL` harus diubah dan server dijalankan ulang. Demo daring hanya
  hidup selama mesin itu menyala dan terhubung.
- HTTPS diterminasi di Cloudflare; aplikasi lokal tetap HTTP di loopback.
- `cloudflared` memanggil aplikasi dari loopback. Tanpa pengaturan proxy, semua pengunjung terbaca sebagai
  `127.0.0.1` dan berbagi satu kuota throttle per bucket (misalnya `live` 120/menit, `audit` dan
  `activation` 30/menit), sehingga satu pengunjung yang ramai bisa membuat yang lain mendapat 429.
  Pengaturannya mengikuti mekanisme `GFC_TRUSTED_PROXIES` dari PR #8: server demo dijalankan dengan
  `GFC_TRUSTED_PROXIES=127.0.0.1,::1`, sehingga `X-Forwarded-For` hanya dipercaya dari loopback.
  Variabel ini harus ada di environment proses, bukan di `.env`, karena framework baru mengekspor `.env`
  setelah middleware dikonfigurasi. Diverifikasi 13 Des 2026 di server demo (build PR #8): setelah
  pengunjung pertama mendapat 429 pada permintaan ke-31 ke `/api/v1/gfc/audit/log`, pengunjung kedua tetap
  mendapat 200.
- Seed baru berarti kunci akar baru. Ponsel yang pernah diaktivasi ke server lain harus diaktivasi ulang
  lewat QR dari konsol ini, karena APK mengambil kunci akar dari `/sync`.
