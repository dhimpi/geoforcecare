# Identitas visual GeoForceCare

Logo terpilih: **A · Puncak Jejaring** (dipilih tim, 13 Des 2026). Dua konsep lain (B · Denyut Hadir, titik dengan gelombang sinyal; C · Kontur Ledger, garis kontur bertumpuk) tidak dilanjutkan. Konsep B terlalu mirip ikon Wi-Fi di ukuran kecil, dan C mirip tanda pangkat atau panah "naik".

Untuk melihat semua aset beserta batas zona aman masker platform, buka `pratinjau.html` lewat server lokal:

```powershell
python -m http.server 8765 --directory docs/brand
```

## Makna

Gunung digambar sebagai **graf mesh**. Titik di kedua kaki dan di tengah gunung saling terhubung, seperti ponsel pendaki yang saling me-relay beacon lewat BLE tanpa sinyal seluler. Titik puncak berwarna jingga: satu orang yang **tercatat hadir**. GFC tidak memantau gunungnya, tetapi orang yang ada di gunung, dan logo ini menegaskan hal itu.

## Batasan yang dipegang

- **Bukan identitas resmi.** Tidak memakai logo, lambang, warna khas, atau tipografi PVMBG, Badan Geologi, maupun MAGMA Indonesia (CLAUDE.md §2.2). Tidak ada perisai, bintang, Garuda, atau bentuk lambang instansi.
- **Tidak menggambarkan letusan.** Tidak ada asap, lava, kawah merah, atau segitiga peringatan, agar logo tidak terbaca sebagai status gunung atau kanal peringatan resmi.
- **Tanpa merah.** Merah dibiarkan untuk makna bahaya di UI, bukan untuk merek.
- Belum ada pemeriksaan merek dagang; sebelum dipakai publik, cek kemiripan di pangkalan data merek DJKI (PDKI).

## Berkas

| Berkas | Isi | Pakai untuk |
|---|---|---|
| `logo-terang.svg` / `logo-gelap.svg` | Ikon + wordmark, latar transparan | Header web, dokumen, slide, README |
| `ikon-terang.svg` / `ikon-gelap.svg` | Ikon di ubin membulat (Rimba / Malam) | Avatar, ikon di dalam aplikasi |
| `favicon.svg` | Sama dengan `ikon-terang.svg` | `<link rel="icon" type="image/svg+xml">` |
| `png/ikon-terang-{16…512}.png`, `png/ikon-gelap-{64,512}.png` | Render PNG ubin membulat, sudut transparan | Tempat yang tidak menerima SVG |
| `web/favicon.ico` | 16, 32, 48 px | Favicon cadangan (`apps/web/public/favicon.ico`) |
| `web/icon-192.png`, `web/icon-512.png` | Ubin membulat | Manifest PWA, `purpose: "any"` |
| `web/icon-maskable-512.png` | Persegi penuh, ikon di lingkaran aman 80% | Manifest PWA, `purpose: "maskable"` |
| `web/apple-touch-icon.png` | 180 px, persegi penuh (iOS membulatkan sendiri) | `<link rel="apple-touch-icon">` |
| `android/res/…` | Ikon adaptif (VectorDrawable) + PNG legacy mdpi–xxxhdpi | Salin ke `android/app/src/main/res/` |
| `android/play-store-512.png` | 512 px persegi penuh | Listing Play Store |
| `src/*.svg` | Sumber antara untuk render | Jangan dipakai langsung |

Contoh `<head>` untuk web:

```html
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="icon" href="/favicon.ico" sizes="48x48">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
```

Android: `AndroidManifest.xml` → `android:icon="@mipmap/ic_launcher"` dan `android:roundIcon="@mipmap/ic_launcher_round"`. Ikon adaptif memakai lapisan latar `@color/ic_launcher_background` (Rimba), lapisan depan vektor, dan lapisan `monochrome` untuk ikon bertema Android 13+. Gambar di lapisan depan diskalakan 0,85 sehingga titik terjauhnya ±30 dp dari pusat, di dalam zona aman 66 dp.

## Membuat ulang

Jangan menyunting SVG atau PNG dengan tangan. Geometri dan warna ada di `generate_logos.py`, dan PNG/ICO dirender dari geometri yang sama oleh `render_png.py`:

```powershell
python docs/brand/generate_logos.py docs/brand
```

```powershell
python docs/brand/render_png.py docs/brand
```

`generate_logos.py` cukup memakai pustaka standar Python. `render_png.py` butuh Pillow (MIT-CMU, dicatat di `docs/THIRD_PARTY.md`) dan menggambar pada skala 8× lalu memperkecilnya, tanpa browser atau renderer SVG.

## Palet

| Nama | Hex | Peran |
|---|---|---|
| Rimba | `#0B5D4B` | Warna utama di latar terang; ubin ikon |
| Tinta | `#10201B` | Teks di latar terang |
| Kertas | `#F6F4EE` | Latar terang |
| Malam | `#0C1714` | Latar gelap; ubin ikon gelap |
| Mint | `#6FD9B8` | Warna utama di latar gelap |
| Salju | `#EEF3F0` | Teks di latar gelap |
| Sinyal | `#F2A23C` | Aksen (titik "hadir") di latar gelap atau di ubin Rimba |
| Sinyal Tua | `#B4620E` | Aksen di latar terang |

Rasio kontras (WCAG 2.x, dihitung dari nilai hex di atas):

| Pasangan | Rasio | Keterangan |
|---|---|---|
| Tinta di Kertas | 15,34 : 1 | teks, lolos AAA |
| Rimba di Kertas | 7,12 : 1 | teks, lolos AAA |
| Putih di Rimba | 7,83 : 1 | teks/ikon, lolos AAA |
| Salju di Malam | 16,30 : 1 | teks, lolos AAA |
| Mint di Malam | 10,71 : 1 | teks, lolos AAA |
| Sinyal di Malam | 8,72 : 1 | teks, lolos AAA |
| Sinyal Tua di Kertas | 4,07 : 1 | grafis (≥ 3 : 1); teks besar saja |
| Sinyal di Rimba | 3,73 : 1 | grafis (≥ 3 : 1); **jangan** untuk teks |

Jingga hanya dipakai untuk titik aksen, bukan untuk teks kecil.

## Cara pakai

- **Ruang kosong:** sisakan jarak minimal setinggi titik jingga di sekeliling logo.
- **Ukuran minimum:** lockup (ikon + wordmark) minimal 120 px lebar; di bawah itu pakai ikon saja. Ikon saja tetap terbaca sampai 16 px.
- **Jangan:** mengubah warna di luar palet, memberi bayangan/gradien, memutar, meregangkan, menambahkan teks "resmi", atau menyandingkan dengan logo PVMBG/Badan Geologi/MAGMA seolah satu lembaga.
- **Penyangkalan tetap wajib** di setiap layar yang menampilkan data MAGMA: "Bukan kanal peringatan resmi PVMBG". Logo tidak menggantikan atribusi sumber.
- **Mode SIMULASI** memakai logo yang sama; watermark SIMULASI tetap ditampilkan terpisah, bukan dengan mengubah logo.

## Wordmark dan fon (belum final)

Wordmark di `logo-*.svg` masih berupa elemen `<text>` dengan tumpukan fon `Plus Jakarta Sans`, `Inter`, lalu fon sistem, sehingga tampilannya bisa sedikit berbeda antar komputer. Aset ikon (SVG, PNG, ICO, Android) tidak memuat teks dan tidak terpengaruh. Langkah berikutnya:

1. Pilih fon berlisensi SIL OFL (usulan: Plus Jakarta Sans, karya Tokotype, Indonesia; atau Inter). Catat versi dan lisensinya di `docs/THIRD_PARTY.md`.
2. Ubah teks wordmark menjadi path agar logo tidak bergantung pada fon yang terpasang.
3. Jangan memakai fon proprietary (mis. Segoe UI) untuk wordmark final.
