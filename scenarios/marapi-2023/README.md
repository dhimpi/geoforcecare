# Skenario `marapi-2023` (SINTETIS)

Replay sintetis yang terinspirasi kasus erupsi Marapi 3 Desember 2023 (CLAUDE.md §1, §10.3):
75 pendaki **sintetis**, zona **sintetis** radius 3 km dari titik kawah, peringatan pada waktu T.
Tidak memakai data pribadi korban nyata. Semua keluaran bermode `SIMULASI`.

Jalankan (setelah `gfc-sim` selesai, Hari 3):

```bash
just sim scenario=marapi-2023
```

## Metrik yang dilaporkan

Semua metrik harus hasil pengukuran yang bisa diulang (seed + commit dicatat). Belum ada yang diukur.

| Metrik | Nilai |
|---|---|
| Waktu sampai headcount pasti | [BELUM DIUKUR] |
| Recall keterpaparan saat booking | [BELUM DIUKUR] |
| Recall keterpaparan saat peringatan | [BELUM DIUKUR] |
| Tingkat penolakan beacon palsu / replay / relay-jauh | [BELUM DIUKUR] |
| Tingkat lolos beacon asli | [BELUM DIUKUR] |
| Latensi deteksi non-responder | [BELUM DIUKUR] |
| Kurva Kaplan-Meier waktu respons | [BELUM DIUKUR] |
| Galat prakiraan baterai (MAE/CRPS) pada log baterai NYATA ponsel tim | [BELUM DIUKUR] |
| Overhead daya per mode duty-cycle (ponsel nyata, ≥ 3 model) | [BELUM DIUKUR] |
| Throughput verifikasi beacon (`criterion`) | lihat `docs/BENCHMARKS.md` |
