"""Prakiraan baterai ponsel pendaki (CLAUDE.md §9).

Metode: `rafiqalhaa/chronos2-battery-mesh` (fine-tune `amazon/chronos-2`, Apache-2.0)
dengan kovariat masa lalu (`temp_c`, `rssi_dbm`) dan kovariat masa depan = jadwal
duty-cycle mesh (`Camp`/`Trek`/`Burst`/`Siaga`/`Cadangan`/`Gateway`).
Keluaran: kuantil `p10`/`p50`/`p90` dan ETA baterai habis (`BatteryForecast` di
`proto/gfc/v1/ml.proto`).
"""

from .forecaster import (
    CUTOFF_SOC,
    DEFAULT_HORIZON_STEPS,
    DEFAULT_RSSI_DBM,
    DEFAULT_TEMP_C,
    DUTY_MODE_NAMES,
    MODE_FEATURES,
    MODEL_ID,
    STEP_MINUTES,
    BatteryForecaster,
    BatteryForecastResult,
    BatterySample,
    PreparedSeries,
    compute_tte_minutes,
    encode_modes,
    prepare_series,
    resolve_mode_name,
)

__all__ = [
    "CUTOFF_SOC",
    "DEFAULT_HORIZON_STEPS",
    "DEFAULT_RSSI_DBM",
    "DEFAULT_TEMP_C",
    "DUTY_MODE_NAMES",
    "MODEL_ID",
    "MODE_FEATURES",
    "STEP_MINUTES",
    "BatteryForecastResult",
    "BatteryForecaster",
    "BatterySample",
    "PreparedSeries",
    "compute_tte_minutes",
    "encode_modes",
    "prepare_series",
    "resolve_mode_name",
]
