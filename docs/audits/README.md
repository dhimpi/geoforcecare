# docs/audits/

Keluaran mentah audit dependensi, bertanggal (UTC), dibuat oleh `just audit` (CLAUDE.md §2.3, §11).
CI menjalankan resep yang sama di setiap push dan menyimpan hasilnya sebagai artefak `audits`.

| File | Perintah |
|---|---|
| `YYYY-MM-DD-cargo-audit.txt` | `cargo audit` (workspace `crates/`) |
| `YYYY-MM-DD-cargo-audit-web.txt` | `cargo audit` di `apps/web` (`Cargo.lock` terpisah dari workspace) |
| `YYYY-MM-DD-cargo-deny.txt` | `cargo deny check licenses advisories` |
| `YYYY-MM-DD-pip-audit.txt` | `uv run pip-audit` (di `ml/`) |
| `YYYY-MM-DD-npm-audit.txt` | `npm audit` (di `apps/web`) |

Jangan mengedit keluaran secara manual. Temuan yang diterima (mis. tidak berdampak) dijelaskan di
commit/ADR, bukan dengan mengubah file audit. Resep membuang kode warna ANSI agar berkas berupa teks
bersih.

## Hasil terlampir

### 2026-12-12 (artefak CI)

Disalin dari artefak `audits` GitHub Actions run 49019814435, job "just audit", commit `5727b47`
(`dhimpi/trust-ledger-web`). Kode warna ANSI dibuang saat disalin; teks lain apa adanya.

| Audit | Hasil |
|---|---|
| `cargo audit` (327 crate) | 0 kerentanan; 1 peringatan yang diizinkan: `basic-toml` 0.1.10 tidak lagi dirawat (RUSTSEC-2026-0374, belum ada versi perbaikan) |
| `cargo deny check licenses advisories` | advisories ok, licenses ok (peringatan: izin `BSD-2-Clause` di `deny.toml` tidak terpakai) |
| `pip-audit` | tidak ada kerentanan yang diketahui; `torch` 2.15.0+cpu (dari indeks PyTorch, bukan PyPI) dan paket lokal `gfc-ml` tidak bisa diaudit |
| `npm audit` | 0 kerentanan |

Belum tercakup run ini: `apps/web/Cargo.lock` (448 crate). Resep `just audit` kini mengauditnya ke
`…-cargo-audit-web.txt` mulai run CI berikutnya. Pra-cek 13 Des 2026 ke basis data OSV (yang memuat
advisory RustSec) untuk ke-448 crate itu: 0 advisory.

Dependensi Android (Gradle) belum dipindai alat audit. Pra-cek OSV 13 Des 2026 untuk 17 artefak
langsung di `android/app/build.gradle.kts` (tanpa transitif): 0 advisory.

Laporan audit kode (bukan dependensi): `2026-12-12-trust-ledger-web-audit.md` dan `laporan.docx`.
