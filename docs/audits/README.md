# docs/audits/

Keluaran mentah audit dependensi, bertanggal, dibuat oleh `just audit` (CLAUDE.md §2.3, §11):

| File | Perintah |
|---|---|
| `YYYY-MM-DD-cargo-audit.txt` | `cargo audit` |
| `YYYY-MM-DD-cargo-deny.txt` | `cargo deny check licenses advisories` |
| `YYYY-MM-DD-pip-audit.txt` | `uv run pip-audit` (di `ml/`) |
| `YYYY-MM-DD-npm-audit.txt` | `npm audit` (di `apps/web`, setelah proyek web dibuat) |

Jangan mengedit keluaran secara manual. Temuan yang diterima (mis. tidak berdampak) dijelaskan di
commit/ADR, bukan dengan mengubah file audit.
