# Skenario `marapi-2023` (SINTETIS)

Replay sintetis yang terinspirasi kasus erupsi Marapi 3 Desember 2023 (CLAUDE.md §1, §10.3):
75 pendaki **sintetis**, zona **sintetis** radius 3 km dari titik kawah, peringatan pada waktu T.
Tidak memakai data pribadi korban nyata. Semua keluaran bermode `SIMULASI`.

Jalankan:

```bash
just sim scenario=marapi-2023
```

`gfc-sim` membaca `[scenario] name`, `[hikers] count`, `[mountain] crater_lat/crater_lon`, dan
`[zone] kind/radius_km` dari `scenario.toml`; `--hikers`/`--steps` di CLI menimpa skenario hanya bila
diberikan. Titik pusat zona sintetis adalah koordinat Marapi dari MAGMA Indonesia, PVMBG
(`/api/v2/volcano/list`, diambil 10 Des 2026). Waktu peringatan, respons, dan pola baterai di
`scenario.toml` **belum** dipakai simulator. Bundel diverifikasi di ledger dalam memori dan ringkasannya
dicetak di terminal; simulator belum mengirim ke endpoint ingest web.

## Hasil uji fungsional (13 Des 2026)

Keluaran deterministik (kunci dan waktu mulai tetap), dijaga test `cargo test -p gfc-sim`. Ini hasil
uji fungsi, bukan metrik kinerja.

| Perintah | Hasil |
|---|---|
| `just sim scenario=marapi-2023` | 75 pendaki × 4 langkah = 300 rekaman, 300 diterima, headcount zona sintetis 75 orang (orang, bukan observasi) |
| `… --inject-forged` | 1 beacon dengan MAC rusak ditolak (`bad_mac`) |
| `… --inject-replay` | 1 beacon yang diputar ulang di bundel yang sama ditolak (`replay`) |
| `… --inject-relay-far` | 1 beacon asli yang dilaporkan relay dari ~22 km ditolak (`implausible`); 3 beacon berikutnya dari pendaki yang sama tetap diterima, headcount tetap 75 |
| `… --inject-forged --inject-replay --inject-relay-far` | 301 rekaman, 298 diterima, 3 ditolak (masing-masing 1 `bad_mac`, `replay`, `implausible`) pada pendaki #1, #2, #3; headcount 75 |

Serangan yang aktif dikenakan ke pendaki berbeda secara berurutan (palsu, replay, relay-jauh), dan
simulator menolak berjalan bila jumlah pendaki lebih sedikit dari jumlah serangan, supaya tiap
serangan ditolak dengan alasannya sendiri. Keluaran teks mencetak rincian per alasan dan pendaki
yang dikenai tiap serangan.

Cek relay-jauh di simulator memakai **jalur sintetis** milik simulator (`SimTrail`: titik yang
diklaim tiap beacon, sebagai pengganti graf jalur OSM yang belum dimuat). Endpoint ingest server
(`apps/web`) belum punya graf jalur dan masih memakai `NoopTrailLocator`, jadi di server relay-jauh
**belum** ditolak (ADR-0006, temuan #5). Demo T2 untuk relay-jauh harus menyebut bahwa ini simulator.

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
