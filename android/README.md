# `android/` — node mesh GeoForceCare

Aplikasi Android (Kotlin + Jetpack Compose). Ini **node mesh**: ponsel pendaki
memancarkan beacon 13 byte lewat BLE, menyimpan bundel untuk DTN, dan mengunggah
bundel ke server saat ada jaringan. Semua kriptografi beacon berasal dari
`crates/gfc-protocol` lewat UniFFI (`crates/gfc-ffi`), tidak ditulis ulang di Kotlin.

iOS **di luar cakupan lomba** dan tidak dibuat.

## Prasyarat

- JDK 17/21, Android SDK dengan platform 34 + build-tools 34/35, NDK 27.
- Rust target Android: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`.
- `cargo install cargo-ndk`.

## Membangun

```bash
# 1. pustaka native + binding Kotlin (dari root repo)
just android-lib        # -> android/app/src/main/jniLibs + app/src/main/java/id/geoforcecare/ffi

# 2. aplikasi
cd android
./gradlew :app:assembleDebug
./gradlew :app:testDebugUnitTest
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
| APK debug | ✅ terbangun 12 Des 2026 (19,2 MB, `app/build/outputs/apk/debug/app-debug.apk`); 17 unit test lulus |
| Beacon 13 byte dari `gfc-protocol` (encode, pseudonym, epoch) | ✅ lewat UniFFI, pustaka native dibangun untuk arm64-v8a/armeabi-v7a/x86_64 |
| Advertise BLE + scan dengan filter company id 0xFFFF | ✅ kode siap; **belum diuji di ponsel** (tidak ada perangkat/emulator di mesin build) |
| GATT summary read + bundle write | ✅ kerangka; pertukaran penuh (client, chunking) belum |
| DTN store, TTL, prioritas, Bloom, spray-and-wait | ✅ unit test |
| Unggah bertanda tangan + tanda terima | ✅ worker; endpoint server `/api/v1/bundles` belum ada |
| Verifikasi `SignedAlert` | ❌ `gfc-trust` belum diekspos ke UniFFI — semua peringatan ditolak (fail-closed) |
| Posisi dari GPS + graf jalur | ❌ belum; segmen diisi manual untuk pengujian |
| Ukuran daya ≤3%/jam mode Trek | ❌ **belum diukur**; rasio radio di UI bukan angka daya |
| Test vector `vectors.json` lewat UniFFI | ⏳ test instrumented sudah ditulis; butuh perangkat/emulator (`just android-vectors`) |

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
