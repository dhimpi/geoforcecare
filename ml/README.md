# gfc-ml — layanan data sains GFC

Memodelkan **manusia** (baterai, posisi, perjumpaan, respons), **bukan gunung**.
Tidak ada model yang memprediksi status, erupsi, lahar, atau tingkat aktivitas gunung api
(CLAUDE.md §2.2, §9). Tidak ada LLM di jalur kritis.

| Modul | Metode | Status |
|---|---|---|
| `battery/` | `rafiqalhaa/chronos2-battery-mesh` (fine-tune Chronos-2) + kovariat duty-cycle | terintegrasi (CPU `float32`) |
| `position/` | Particle filter graf jalur + DEM, Tobler | kerangka (Hari 2) |
| `encounter/` | Komunitas graf kontak BLE (NetworkX) | kerangka |
| `response/` | Changepoint (`ruptures`) + Kaplan-Meier/Cox (`lifelines`) | kerangka (Hari 3) |
| `anomaly/` | Aturan kewajaran + Isolation Forest | kerangka |
| `server.py` | gRPC `gfc.v1.Ml` via Unix socket | `Health` & `ForecastBattery` aktif |

## Perintah

Dari root repo (lihat `justfile`):

```bash
just setup   # termasuk `uv sync` di ml/
just proto   # bangkitkan stub gRPC ke ml/src/gfc/ (gitignored)
just test    # termasuk `uv run pytest`
just check   # termasuk `ruff check` + `ruff format --check`
```

Langsung dari `ml/`:

```bash
uv sync
uv run python -m gfc_ml.codegen
uv run gfc-ml-server --socket /tmp/gfc-ml.sock
uv run pytest
```

Catatan:
- Python 3.12 (`.python-version`); `uv` mengunduhnya otomatis bila belum ada.
- PyTorch memakai indeks **CPU-only** (`[tool.uv.sources]` di `pyproject.toml`).
- Unix domain socket: jalankan server di Linux/WSL2 (lihat `docs/adr/0002-lingkungan-pengembangan.md`).
- `notebooks/` hanya untuk eksperimen & figur; logika produksi wajib di `src/`.
- Fase 2 (JANGAN dipasang di sprint): TabPFN (wajib pin V2), Prithvi-EO-2.0 / TerraMind.
