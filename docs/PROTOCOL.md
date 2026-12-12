# Protokol beacon GFC v1

Spesifikasi lengkap paket beacon 13 byte (CLAUDE.md §6.1) beserta format turunannya.
Implementasi acuan: `crates/gfc-protocol` (Rust, `no_std`). Implementasi kedua yang independen
untuk pemeriksaan silang: `crates/gfc-protocol/reference/beacon_ref.py` (Python + pyca/cryptography).
Test vector emas: `crates/gfc-protocol/tests/vectors.json` (25 positif + 7 negatif).

## 1. Ringkasan

| Sifat | Nilai |
|---|---|
| Ukuran | 13 byte = 104 bit |
| Urutan bit | big-endian, MSB-first (dipak ke `u128`, diambil 104 bit teratas) |
| Pseudonim | 32 bit, berotasi tiap epoch 15 menit |
| Payload terenkripsi | 30 bit (waktu 7 + posisi 16 + status 7) |
| Autentikasi | AES-CMAC dipotong 40 bit (encrypt-then-MAC), mengikat epoch penuh 64 bit |
| Primitif | AES-128, AES-CMAC (RFC 4493), HKDF-SHA256 (RFC 5869) |

## 2. Tata letak bit

```
bit 103                                                                    bit 0
┌─────┬──────────────┬───────────────────────────────────────┬────────────────┐
│ ver │     pid      │   ct30 = time(7) ‖ pos(16) ‖ status(7) │      mac       │
│  2  │      32      │                 30                    │       40       │
└─────┴──────────────┴───────────────────────────────────────┴────────────────┘
```

| Field | Bit | Isi |
|---|---|---|
| `ver` | 2 | `0b01` untuk v1 |
| `pid` | 32 | `trunc32(AES-128-ECB(K_id, epoch_u64_be ‖ 0x00×8))` |
| `time` | 7 | ciphertext: 3 bit `epoch & 0b111` + 4 bit menit-dalam-epoch (0–14) |
| `pos` | 16 | ciphertext: 10 bit `seg_no` (0–1023) + 6 bit `offset` (0–63) |
| `status` | 7 | ciphertext: `sos`(1) `moving`(1) `off_trail`(1) `alert_ack`(1) `battery`(3, level 0–7) |
| `mac` | 40 | `trunc40(AES-CMAC(K_mac, mac_input))` |

Plaintext 30 bit (MSB → LSB):

```
bit 29..27  epoch & 0b111
bit 26..23  minute (0..=14)
bit 22..13  seg_no (0..=1023)
bit 12..7   offset (0..=63)
bit 6       sos
bit 5       moving
bit 4       off_trail
bit 3       alert_ack
bit 2..0    battery_level (0..=7)
```

`trunc32`/`trunc40`/“30 bit teratas” selalu mengambil byte/bit **paling awal** (paling signifikan)
dari keluaran AES/CMAC.

## 3. Waktu

- `epoch = floor(unix_secs / 900)` (15 menit); `minute = floor((unix_secs % 900) / 60)` (0–14).
- Epoch penuh **tidak dikirim**. Tiga bit bawahnya ikut terenkripsi; seluruh 64 bitnya ikut MAC.
- Server mencoba epoch di jendela `epoch(rx_time) ± 1` (`epoch_window`).

## 4. Enkripsi & MAC

```
ks30     = 30 bit teratas dari AES-128-ECB(K_enc, pid_be(4) ‖ epoch_u64_be(8) ‖ 00 00 00 01)
ct30     = plaintext30 XOR ks30
mac_input = "GFC1" ‖ ver(1 byte, 0x01) ‖ pid_be(4) ‖ ct30 rata kanan dalam 4 byte ‖ epoch_u64_be(8)   (21 byte)
mac      = 40 bit teratas dari AES-CMAC(K_mac, mac_input)
```

AES-ECB di sini dipakai sebagai PRF satu blok (bukan mode enkripsi pesan panjang).

## 5. Hierarki kunci (HKDF-SHA256)

```
K_device         = HKDF(ikm = K_device_master, salt = "GFC/v1/device", info = device_id) → 16 byte
K_trip           = HKDF(ikm = K_device,        salt = "GFC/v1/trip",   info = trip_id)   → 32 byte
K_id|K_enc|K_mac = HKDF(ikm = K_trip,          salt = "GFC/v1/beacon", info = "id"|"enc"|"mac") → 16 byte masing-masing
```

- `device_id` dan `trip_id` dimasukkan sebagai **byte mentah**; di produksi keduanya UUID 16 byte
  (urutan byte RFC 9562), bukan string 36 karakter.
- Server hanya menyimpan `K_device_master` (file di luar repo) dan selalu menurunkan ulang `K_trip`.
- Ponsel menerima `K_trip` saat aktivasi dan menyimpannya terbungkus kunci Android Keystore.

## 6. Verifikasi (urutan pemeriksaan)

`decode_verify(keys, epoch, pkt)` memeriksa berurutan dan melaporkan kegagalan **pertama**:

| # | Pemeriksaan | Kode error |
|---|---|---|
| 1 | `ver == 0b01` | `unsupported_version` |
| 2 | `pid == pseudonym(K_id, epoch)` (pid publik, perbandingan biasa) | `pseudonym_mismatch` |
| 3 | MAC 40 bit cocok — **constant-time** (`subtle`) | `bad_mac` |
| 4 | `epoch & 0b111` hasil dekripsi == epoch verifikasi | `epoch_mismatch` |
| 5 | `minute <= 14` | `field_out_of_range` |

Alur server (CLAUDE.md §6.1):
1. Precompute tabel `pid → (trip, epoch)` untuk epoch aktif (epoch relay ± 1).
2. Baca `pid` dari header (tanpa kunci, `parse_header`), cari kandidat `(trip, epoch)`.
3. `decode_verify` dengan kunci trip & epoch kandidat.
4. Tolak bila: MAC salah, di luar jendela epoch, duplikat `(pid, epoch, minute)`, atau tidak wajar
   (jarak GPS relay ke posisi klaim > jangkauan BLE; kecepatan mustahil). Penghitung penolakan:
   `bad_mac`, `replay`, `implausible`, `revoked`, `out_of_window` (`gfc_ledger::reject::RejectReason`).
   **Status di endpoint ingest:** duplikat dan kecepatan saat ini hanya diperiksa di dalam satu bundel,
   dan cek jarak belum aktif karena lokasi jalur belum disambungkan (`NoopTrailLocator`). Lihat ADR-0006.

## 7. Posisi & baterai

- `seg_no` = indeks segmen dalam graf jalur **versi aktif** milik gunung pada trip; segmen ≤ 320 m.
- `offset = round(63 × fraksi sepanjang segmen)` → resolusi ≤ ~5 m (`offset_from_fraction`).
- Keluar jalur: `off_trail = 1` dan `seg_no`/`offset` berisi titik jalur terdekat.
- `battery_pct ≈ level × 100 / 7` (dibulatkan ke terdekat; `battery_pct_from_level`,
  inversnya `battery_level_from_pct`).

## 8. Pembungkus BLE

Manufacturer Specific Data (AD type `0xFF`), company ID **`0xFFFF`** (ID uji Bluetooth SIG,
little-endian di udara):

```
len(1) = 0x10 ‖ type(1) = 0xFF ‖ company(2) = FF FF ‖ beacon(13)   → 17 byte (muat di 31 byte)
```

Android: `AdvertiseData.Builder().addManufacturerData(0xFFFF, beacon)`. Produksi: UUID 16-bit
resmi Bluetooth SIG (roadmap). iOS di luar scope (Manufacturer Data tidak diizinkan di iOS).

## 9. Rekaman observasi relay (27 byte)

```
beacon(13) ‖ rx_time u32 ‖ rx_lat i32 (1e-7°) ‖ rx_lon i32 (1e-7°) ‖ rssi i8 ‖ flags u8
```

- Semua integer big-endian; `flags` dicadangkan (dibawa apa adanya di v1).
- Parser menolak panjang ≠ 27 (`invalid_length`) dan |lat| > 90° / |lon| > 180° (`coordinate_out_of_range`).
- `beacon_id = SHA-256(beacon)[..16]`
- `observation_id = SHA-256(beacon ‖ relay_device_id(16, UUID) ‖ rx_time_u32_be)[..16]`
- Satu beacon dapat punya banyak observasi (bukti posisi tambahan). ID deterministik membuat unggahan
  idempoten dan memungkinkan ponsel memeriksa tanda terima Merkle sebelum menghapus bundel.
- Format ini ada di `gfc-protocol` (bukan `gfc-ledger`) karena Android memakainya lewat `gfc-ffi`.

## 10. Klaim keamanan

- Yang boleh ditulis: peluang pemalsuan buta **2⁻⁴⁰ per percobaan**, **dengan** pembatasan verifikasi
  gagal dan cek kewajaran di server. Jangan menulis "tidak bisa dipalsukan".
- Beacon yang diputar ulang di epoch lain ditolak: `pid` berbeda, dan MAC mengikat epoch penuh
  (lihat vektor negatif `pid_swapped_to_epoch_plus_8`).
- Keterbatasan yang disadari: dalam satu epoch, keystream bergantung pada `(pid, epoch)` saja,
  sehingga dua beacon trip yang sama di epoch yang sama berbagi keystream (XOR-nya membocorkan XOR
  plaintext). Lihat `docs/SECURITY.md` §3.

## 11. Contoh vektor

Dari `tests/vectors.json` (kunci UJI deterministik, bukan rahasia):

| Field | `zero_master_epoch0_min_fields` | `epoch_2023_12_03_0754z` |
|---|---|---|
| device master | `00` × 32 | `d35a4a85…8b38354e` |
| device_id | `00` × 16 | `1bf046f8bae96e5957f771f614781391` |
| trip_id | `00` × 16 | `d6903620afce22f91419c491ab339189` |
| `K_device` | `aab8d6d8cc04f248bb7ca79d67138c2f` | `e3c54a86cd52990bd6ac25f7c8573899` |
| `K_id` | `872434af51d650af4e399d95d7e5b111` | `a2abea39fe60ec67f7070e03afdabb89` |
| `K_enc` | `128fc4f8e2e821466e6e5a8a3c7ac586` | `90d5d6c908080757ddb9f47deb360fe5` |
| `K_mac` | `926071b2cb90de1bb76997b24fa60353` | `f9b8b82569c0e67830f3a9753a54dc3b` |
| epoch | `0` | `1890655` (2023-12-03T07:54:00Z) |
| fields | semua 0 | seg 87, offset 40, moving, battery 5, minute 12 |
| `pid` | `6db03180` | `8ead12f1` |
| paket | `5b6c0c6034532b717d4338b94b` | `63ab44bc5159a9e0149f95dfb0` |

Vektor negatif (harus ditolak dengan kode tertentu): `mac_last_bit_flipped` → `bad_mac`,
`ciphertext_bit_flipped` → `bad_mac`, `replay_next_epoch` → `pseudonym_mismatch`,
`replay_epoch_plus_8` → `pseudonym_mismatch`, `pid_swapped_to_epoch_plus_8` → `bad_mac`,
`version_00` → `unsupported_version`, `wrong_trip_keys` → `pseudonym_mismatch`.

## 12. Pengujian

| Test | Lokasi |
|---|---|
| Wrapper AES-128 (FIPS-197 C.1), AES-CMAC (RFC 4493), HKDF (RFC 5869 kasus 1) | unit test `src/codec.rs`, `src/keys.rs` |
| Round-trip ruang field acak; flip 1 bit di mana pun → ditolak; replay epoch lain → ditolak | `tests/properties.rs` (proptest) |
| Flip setiap bit (104 posisi) → kode error yang tepat | `src/codec.rs` |
| ≥ 20 vektor tetap (+ negatif) | `tests/vectors.rs`, `tests/vectors.json` |
| Implementasi independen Python | `just protocol-xcheck` |
| Vektor yang sama lewat API FFI (yang akan dipanggil Kotlin) | `crates/gfc-ffi/src/bindings.rs` |
| Fuzz `decode_verify` & parser lain tanpa panic | `crates/gfc-protocol/fuzz` (`just fuzz`) |
| Throughput | `benches/beacon.rs` (`just bench`) → `docs/BENCHMARKS.md` |

Bangkitkan ulang vektor **hanya** bila protokol sengaja diubah: `just gen-vectors`, lalu
`just test-rust protocol-xcheck` dan tinjau diff.
