# ADR-0005 — Payload EWS ringkas 77 byte

Status: Diterima (2026-12-12)

## Konteks

Peringatan resmi (`SignedAlert`) memuat teks MAGMA verbatim (`level_text`,
`recommendation_text`) plus atribusi, cap waktu, TTL, dan tanda tangan Ed25519
64 byte. Ukuran JSON jauh melebihi anggaran BLE EWS yang telah ditetapkan:
**77 byte**, dipecah menjadi **7 fragmen × 11 byte** (`crates/gfc-protocol/src/
fragment.rs` sudah hanya mendefinisikan panjang & split/reassemble, bukan isi).
Karena `SignedAlert` penuh tidak mungkin dimuat, perlu diputuskan apa isi 77 byte,
apa yang ditandatangani, bagaimana klien offline memetakan payload ringkas ke teks
verbatim lengkap, dan bagaimana LIVE vs SIMULASI dibedakan.

Batasan:
- Verifikasi offline tidak boleh bergantung pada server.
- Klien tidak menyimpan ID kunci penandatangan; verifier mencoba setiap kunci
  wilayah/otoritas yang valid (sama seperti `SignedAlert::verify` hari ini).
- Teks resmi tetap **byte-for-byte** dan tanda tangan `SignedAlert` penuh tetap
  menjadi otoritas integritas teks (CLAUDE.md §2.2, §6.2).

## Keputusan

**Payload EWS v1 = 13 byte header + 64 byte tanda tangan Ed25519 (total 77).**

Header 13 byte (big-endian, urutan pasti):

| Offset | Ukuran | Field | Keterangan |
|---|---|---|---|
| 0 | 1 | `ver` | `0x01` untuk versi ini |
| 1 | 1 | `mode` | `0x01` = LIVE, `0x02` = SIMULASI (tag `AlertMode`) |
| 2..5 | 3 | `volcano_code` | 3 byte ASCII huruf besar/angka (mis. `MAR`), persis 3 byte |
| 5..13 | 8 | `alert_ref` | `SHA-256(canonical_bytes)[..8]` dari `SignedAlert` |

64 byte tanda tangan:

```
sig = Ed25519(authority) atas  b"GFC/v1/ews-compact" || header13
```

- **`alert_ref` mengikat konten persis**: ia adalah hash dari
  `SignedAlert::canonical_bytes()` (semua field yang ditandatangani: alert_id,
  mode, source, volcano_code, level_text, recommendation_text, timestamps, ttl,
  zone_ref). Klien offline memetakan `alert_ref` ke `SignedAlert` penuh yang
  di-cache dari `GET /v1/gfc/sync`, lalu memverifikasi tanda tangan penuh
  `SignedAlert` (Ed25519 atas `canonical_bytes`) untuk otoritas teks.
- **Tanda tangan header bersifat self-contained**: dengan hanya 77 byte + kunci
  otoritas terpin, klien dapat memastikan payload memang diterbitkan otoritas dan
  membaca `mode`, `volcano_code`, serta `alert_ref` — tanpa perlu teks.
- **LIVE vs SIMULASI** dibedakan di byte `mode`; nilai ini ikut ditandatangani,
  sehingga SIMULASI tidak bisa dinaikkan menjadi LIVE tanpa memutus tanda tangan
  header. UI tetap wajib memverifikasi `SignedAlert` penuh sebelum menampilkan
  teks, dan membandingkan `mode` serta `alert_ref`-nya.

## Konsekuensi

- `gfc-trust` mengekspos:
  - `SignedAlert::ews_compact_header() -> EwsCompactHeader`
  - `SignedAlert::ews_payload(signer) -> [u8; 77]`
  - `verify_ews_payload(&[u8; 77], authority_pubkey) -> EwsCompactHeader`
  - `EwsCompactHeader::{to_bytes, from_bytes}`.
- `gfc-protocol::split_ews_payload` tidak berubah (hanya transport).
- Penerbitan alert (`POST /v1/gfc/alerts/issue`) menyimpan 7 fragmen ke
  `alert_fragments` dalam transaksi yang sama dengan `signed_alerts`
  (idempoten `ON CONFLICT DO NOTHING`).
- `GET /v1/gfc/sync` dan `GET /v1/gfc/alerts/{id}/fragments` menyajikan fragmen
  berurutan `idx 0..6`, 11 byte, sebagai hex (konvensi API yang ada: byte field
  diserialisasi sebagai `Vec<u8>`/array JSON; fragmen disajikan sebagai hex agar
  ringkas).
- Kode error baru `invalid_volcano_code` (bila `volcano_code` bukan 3 byte ASCII
  besar/angka) ditambahkan ke `TrustError` dan dipetakan di `GfcError`.
- Tidak ada versi `ver` lain selama v1; perubahan format = `ver` baru + ADR baru.
