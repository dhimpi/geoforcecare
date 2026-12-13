# `android/` — node mesh GeoForceCare

Aplikasi Android (Kotlin + Jetpack Compose). Ini **node mesh**: ponsel pendaki
memancarkan beacon 13 byte lewat BLE, menyimpan bundel untuk DTN, dan mengunggah
bundel ke server saat ada jaringan. Semua kriptografi beacon berasal dari
`crates/gfc-protocol` lewat UniFFI (`crates/gfc-ffi`), tidak ditulis ulang di Kotlin.

## Dua varian APK

| Varian | applicationId | Fitur |
|---|---|---|
| **Pendaki** (`hiker`) | `id.geoforcecare.hiker` | QR aktivasi perjalanan, beacon 13 byte, pindai beacon sekitar, unggah bundel, terima EWS |
| **Masyarakat KRB** (`krb_resident`) | `id.geoforcecare.krb` | QR aktivasi warga (tanpa `trip_id`), **tanpa** beacon perjalanan, penerima EWS via `/sync` dan fragmen BLE, relay bundel 27 byte |

QR dari dashboard membawa `kind`; aplikasi menolak QR milik varian lain. Kunci ECDSA P-256 dibuat di Android Keystore saat aktivasi, dan `device_key`/`booking_token` (hiker) atau token operator (KRB) tidak pernah disimpan di QR.

iOS **di luar cakupan lomba** dan tidak dibuat.

## Prasyarat

- JDK 17/21, Android SDK dengan platform 34 + build-tools 34/35, NDK 27.
- Rust target Android: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`.
- `cargo install cargo-ndk`.

## Membangun

```bash
# 1. pustaka native + binding Kotlin (dari root repo)
just android-lib        # -> android/app/src/main/jniLibs + app/src/main/java/id/geoforcecare/ffi

# 2. aplikasi (dua varian terpisah)
cd android
./gradlew :app:assembleHikerDebug :app:assembleKrbDebug
# app/build/outputs/apk/hiker/debug/app-hiker-debug.apk
# app/build/outputs/apk/krb/debug/app-krb-debug.apk
./gradlew :app:testHikerDebugUnitTest
```

`local.properties` tidak di-commit; isi `sdk.dir` bila `ANDROID_HOME` belum diset.

## Struktur

| Folder | Isi |
|---|---|
| `mesh/` | `MeshService` (foreground, tipe `connectedDevice|location`), `BleAdvertiser` (Manufacturer Data 0xFFFF, 13 byte), `BleScanner`, `GattBundleServer` (summary read, bundle write), `DutyCycle`, `BeaconEncoder` (UniFFI) |
| `dtn/` | Room `BundleDatabase`, `BundleStore` (TTL 48 jam, batas ukuran, tanda terima), `BloomFilter` (summary vector), `SprayAndWait` |
| `sync/` | `UploadWorker` (WorkManager, syarat jaringan, tanda tangan ECDSA P-256), `SyncScheduler` |
| `trust/` | `TripKeyStore` (K_trip dibungkus AES-GCM Keystore), `DeviceKeyStore` (ECDSA P-256 Keystore), `AlertVerifier` (fail-closed) |
| `ui/` | Compose: Status, Perjalanan, Peringatan, Bundel, Pengaturan |
| `ffi/` | **Dibangkitkan** oleh `just android-lib`, tidak di-commit |

## Status jujur

| Bagian | Status |
|---|---|
| Dua varian APK debug | *Terbangun 13 Des 2026: `app-hiker-debug.apk` 25.110.889 B dan `app-krb-debug.apk` 25.110.895 B; keduanya terpasang dan aktivasi lewat backend lokal di emulator |
| QR aktivasi | *Parser payload v1 + pemindai ZXing; validasi `kind` menolak QR varian lain; aktivasi manual (tanpa kamera) diuji di emulator. Pemindaian kamera belum diuji di ponsel fisik |
| Beacon 13 byte dari `gfc-protocol` | *lewat UniFFI; advertisement berjalan di emulator (`Beacon terkirim` bertambah). Uji antar-ponsel fisik belum |
| Advertise BLE + scan 0xFFFF | *hiker advertise beacon 13 byte, KRB advertise fragmen EWS (index + 11 byte); scan menerima keduanya |
| Sinkronisasi + TrustStore | *tanda tangan perangkat, rantai sertifikat (`verifyDeviceChain`) valid, revokasi diterapkan, alert Ed25519 terverifikasi |
| EWS 77 byte | *7x11 dirakit via `reassembleEwsPayload`; `alert_ref` dicocokkan dengan `SignedAlert` terverifikasi. Catatan: server menandatangani EWS dengan kunci receipt, sedangkan `verifyEwsPayloadFfi` memverifikasi dengan kunci wilayah, jadi aplikasi memakai kecocokan ref |
| Unggah bundel + receipt | *`bundleSigningPayload` (FFI) + ECDSA; bundel hanya dihapus bila `merkle_root` ada dan `accepted_count > 0` |
| GATT summary read + bundle write | *server GATT ada; pertukaran klien penuh (chunking, spray-and-wait lintas perangkat) belum |
| DTN store, TTL, prioritas, Bloom | *unit test |
| Posisi dari GPS + graf jalur | *belum; segmen diisi manual untuk pengujian |
| Ukuran daya <=3%/jam mode Trek | *belum diukur; rasio radio di UI bukan angka daya |
| Test vector `vectors.json` lewat UniFFI | *test instrumented tersedia; butuh perangkat/emulator (`just android-vectors`) |

## Aturan wajib

- Native Kotlin (bukan Flutter): advertising + foreground service butuh native.
- Izin diminta dengan alasan jelas dalam Bahasa Indonesia; tanpa izin, fitur tidak dipaksakan.
- Konsumsi daya **diukur** di ≥ 3 model ponsel (target desain ≤ 3%/jam mode Trek), bukan diasumsikan.
- Peringatan hanya tampil bila tanda tangan valid dan belum kedaluwarsa, dengan sumber, waktu terbit,
  waktu diterima, penyangkalan, dan watermark bila `mode=SIMULASI`.

## Catatan kepatuhan

- Tidak ada panggilan MAGMA dari aplikasi; status resmi hanya lewat server GFC.
- Peringatan yang tanda tangannya belum terverifikasi **tidak** ditampilkan.
- Mode SIMULASI/LIVE dipisah oleh kolom `mode` di bundel; UI tidak mencampur.
- Tidak ada logo PVMBG/Badan Geologi, dan penyangkalan resmi tampil di Pengaturan.
