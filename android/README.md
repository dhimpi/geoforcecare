# android/ — node mesh (Kotlin + Jetpack Compose)

Proyek Gradle dibuat pada **Hari 2** (CLAUDE.md §8, §16). Folder ini mencatat struktur & kontraknya.

```
android/
├── app/src/main/java/id/geoforcecare/
│   ├── mesh/   # foreground service MeshService, BLE advertise/scan/GATT, duty-cycle
│   ├── dtn/    # bundle store (Room), summary vector (Bloom filter), spray-and-wait
│   ├── sync/   # WorkManager upload batch bertanda tangan + tanda terima
│   ├── trust/  # Android Keystore (ECDSA P-256), verifikasi SignedAlert
│   └── ui/     # layar pendaki
├── app/src/main/jniLibs/   # hasil `just android-lib` (cargo-ndk, gitignored)
└── build.gradle.kts
```

Kontrak dengan inti Rust:
- Semua kriptografi beacon lewat `crates/gfc-ffi` (UniFFI) — **tidak** diimplementasikan ulang di Kotlin.
- Beacon diiklankan sebagai Manufacturer Specific Data, company ID `0xFFFF` (ID uji):
  `AdvertiseData.Builder().addManufacturerData(0xFFFF, beacon13)`.
- Test wajib: jalankan `crates/gfc-protocol/tests/vectors.json` lewat binding UniFFI; hasil harus identik dengan Rust.

Aturan:
- Native Kotlin (bukan Flutter) untuk lapisan BLE/DTN; wajib foreground service (`connectedDevice`, `location`).
- Izin diminta dengan alasan jelas dalam Bahasa Indonesia.
- Konsumsi daya **diukur** di ≥ 3 model ponsel (target desain: overhead ≤ 3%/jam di mode Trek) — bukan diasumsikan.
- Peringatan hanya ditampilkan bila tanda tangan valid & belum kedaluwarsa; tampilkan sumber, waktu terbit,
  waktu diterima, penyangkalan, dan watermark bila `mode=SIMULASI`.
- iOS di luar scope lomba.
