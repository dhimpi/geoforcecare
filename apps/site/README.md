# `apps/site` — situs publik GeoForceCare

Situs statis (HTML/CSS/JS, tanpa build step) untuk publik: profil proyek, ringkasan fitur,
dan ajakan mengunduh APK lewat GitHub Releases. **Bukan** konsol operator; konsol admin
berjalan terpisah di `geoforcecare-backend/apps/web` (port 8001).

## Menjalankan

```bash
node apps/site/serve.mjs 8002
# http://127.0.0.1:8002
```

Tidak ada dependensi npm. Server hanya menyajikan berkas dari folder ini dan menolak
path di luar folder.

## Halaman

| Berkas | Isi |
|---|---|
| `index.html` | Beranda: masalah, empat lapisan, fitur, cara kerja, pilar EWS, status jujur, CTA |
| `profil.html` | Profil/dashboard proyek: ringkasan, status per komponen, data proyek, tautan rilis |
| `unduh.html` | Panduan unduh APK, persyaratan, langkah pemasangan, batasan |

## Mengubah tautan rilis

Semua tautan unduhan mengarah ke
`https://github.com/dhimpi/geoforcecare/releases/latest`. Bila repo atau nama aset berubah,
perbarui tautan tersebut di ketiga halaman (cari `releases/latest`). Tidak ada URL unduhan
dari server pihak ketiga.

## Batasan

- Tidak ada data contoh atau angka karangan; status pengembangan ditulis apa adanya.
- Menyangkalan resmi ("bukan kanal peringatan resmi PVMBG") tampil di footer setiap halaman.
- Tidak memakai layanan pihak ketiga (font, CDN, analitik); semua aset lokal.
