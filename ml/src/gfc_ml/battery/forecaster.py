"""Prakiraan baterai ponsel pendaki dengan `rafiqalhaa/chronos2-battery-mesh`.

Model adalah fine-tune `amazon/chronos-2` (Apache-2.0) dengan kovariat masa lalu
(`temp_c`, `rssi_dbm`, dan fitur duty-cycle) serta kovariat masa depan yang
diketahui (`power_tier`, `radio_duty`, `gps_active`) pada resolusi 15 menit.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

import numpy as np

if TYPE_CHECKING:
    from gfc.v1 import ml_pb2

MODEL_ID = "rafiqalhaa/chronos2-battery-mesh"
STEP_MINUTES = 15
STEP_SECONDS = STEP_MINUTES * 60
DEFAULT_HORIZON_STEPS = 48
MAX_HISTORY_STEPS = 512
MAX_HORIZON_STEPS = 192
CUTOFF_SOC = 5.0
DEFAULT_TEMP_C = 18.0
DEFAULT_RSSI_DBM = -75.0

# Mapping nilai integer proto DutyMode (proto/gfc/v1/ml.proto) ke nama mode
# di skema `rafiqalhaa/chronos2-battery-mesh`.
DUTY_MODE_NAMES: dict[int, str] = {
    0: "Camp",
    1: "Trek",
    2: "Burst",
    3: "Siaga",
    4: "Cadangan",
    5: "Gateway",
}

MODE_FEATURES: dict[str, dict[str, float]] = {
    "Cadangan": {"power_tier": 0.10, "radio_duty": 0.05, "gps_active": 0.0},
    "Camp": {"power_tier": 0.25, "radio_duty": 0.20, "gps_active": 0.0},
    "Siaga": {"power_tier": 0.40, "radio_duty": 0.45, "gps_active": 0.0},
    "Trek": {"power_tier": 0.60, "radio_duty": 0.50, "gps_active": 1.0},
    "Gateway": {"power_tier": 0.85, "radio_duty": 0.90, "gps_active": 0.2},
    "Burst": {"power_tier": 1.00, "radio_duty": 1.00, "gps_active": 1.0},
}


@dataclass(frozen=True, slots=True)
class BatterySample:
    """Satu titik riwayat baterai sebelum resampling ke grid 15 menit."""

    t_unix: int
    level_pct: float
    duty_mode: int | str
    temp_c: float | None = None
    rssi_dbm: float | None = None


@dataclass(frozen=True, slots=True)
class PreparedSeries:
    """Deret riwayat baterai dan kovariat yang siap masuk Chronos-2."""

    last_t_unix: int
    last_soc: float
    soc: np.ndarray
    temp_c: np.ndarray
    rssi_dbm: np.ndarray
    past_modes: list[str]
    future_modes: list[str]


@dataclass(frozen=True, slots=True)
class BatteryForecastResult:
    """Keluaran prakiraan baterai terkalibrasi (p10/p50/p90) dan ETA habis."""

    p10: np.ndarray
    p50: np.ndarray
    p90: np.ndarray
    tte_p10_min: float | None
    tte_p50_min: float | None
    tte_p90_min: float | None
    empty_eta_unix_p10: int | None
    empty_eta_unix_p50: int | None
    empty_eta_unix_p90: int | None
    step_minutes: int
    model: str


def resolve_mode_name(mode: int | str) -> str:
    """Konversi kode integer atau nama mode menjadi nama kanonik model."""
    if isinstance(mode, bool):
        raise ValueError(f"duty_mode tidak valid: {mode!r}")
    if isinstance(mode, int):
        name = DUTY_MODE_NAMES.get(mode)
        if name is None:
            raise ValueError(f"kode duty_mode tidak dikenal: {mode} (harus 0..5)")
        return name
    if isinstance(mode, str):
        cleaned = mode.strip().lower()
        for candidate in MODE_FEATURES:
            if candidate.lower() == cleaned:
                return candidate
        raise ValueError(f"nama duty_mode tidak dikenal: {mode!r}")
    raise ValueError(f"tipe duty_mode tidak didukung: {type(mode).__name__}")


def encode_modes(modes: Sequence[str]) -> dict[str, np.ndarray]:
    """Ubah urutan nama mode menjadi fitur numerik Chronos-2."""
    power_tier = np.array([MODE_FEATURES[m]["power_tier"] for m in modes], dtype=np.float32)
    radio_duty = np.array([MODE_FEATURES[m]["radio_duty"] for m in modes], dtype=np.float32)
    gps_active = np.array([MODE_FEATURES[m]["gps_active"] for m in modes], dtype=np.float32)
    return {
        "power_tier": power_tier,
        "radio_duty": radio_duty,
        "gps_active": gps_active,
    }


def compute_tte_minutes(
    curve: np.ndarray,
    last_soc: float,
    step_minutes: int = STEP_MINUTES,
    cutoff_soc: float = CUTOFF_SOC,
) -> float | None:
    """Hitung estimasi waktu menuju ambang baterai `cutoff_soc` dalam menit."""
    if last_soc <= cutoff_soc:
        return 0.0
    below = np.where(curve <= cutoff_soc)[0]
    if len(below) == 0:
        return None
    hit = int(below[0])
    prev_soc = last_soc if hit == 0 else float(curve[hit - 1])
    curr_soc = float(curve[hit])
    frac = (prev_soc - cutoff_soc) / max(prev_soc - curr_soc, 1e-6)
    return round((hit + float(np.clip(frac, 0.0, 1.0))) * step_minutes, 1)


def _optional_float(obj: Any, name: str) -> float | None:
    if isinstance(obj, dict):
        val = obj.get(name)
    elif hasattr(obj, "HasField"):
        try:
            val = getattr(obj, name) if obj.HasField(name) else None
        except ValueError:
            val = getattr(obj, name, None)
    else:
        val = getattr(obj, name, None)
    if val is None:
        return None
    fval = float(val)
    if not math.isfinite(fval):
        raise ValueError(f"nilai {name} harus berhingga, bukan {val!r}")
    return fval


def _extract_sample(raw: Any) -> BatterySample:
    if isinstance(raw, BatterySample):
        t_unix = int(raw.t_unix)
        level_pct = float(raw.level_pct)
        duty_mode: int | str = raw.duty_mode
        temp_c = raw.temp_c
        rssi_dbm = raw.rssi_dbm
    elif isinstance(raw, dict):
        t_unix = int(raw["t_unix"])
        level_pct = float(raw["level_pct"])
        duty_mode = raw["duty_mode"]
        temp_c = _optional_float(raw, "temp_c")
        rssi_dbm = _optional_float(raw, "rssi_dbm")
    else:
        t_unix = int(raw.t_unix)
        level_pct = float(raw.level_pct)
        duty_mode = raw.duty_mode
        temp_c = _optional_float(raw, "temp_c")
        rssi_dbm = _optional_float(raw, "rssi_dbm")

    if t_unix < 0:
        raise ValueError(f"t_unix tidak boleh negatif: {t_unix}")
    if not math.isfinite(level_pct):
        raise ValueError(f"level_pct harus berhingga, bukan {level_pct!r}")
    if temp_c is not None and not math.isfinite(temp_c):
        raise ValueError(f"temp_c harus berhingga, bukan {temp_c!r}")
    if rssi_dbm is not None and not math.isfinite(rssi_dbm):
        raise ValueError(f"rssi_dbm harus berhingga, bukan {rssi_dbm!r}")

    resolve_mode_name(duty_mode)
    clamped_pct = float(np.clip(level_pct, 0.0, 100.0))
    return BatterySample(
        t_unix=t_unix,
        level_pct=clamped_pct,
        duty_mode=duty_mode,
        temp_c=temp_c,
        rssi_dbm=rssi_dbm,
    )


def prepare_series(
    history: Sequence[Any],
    planned_duty_modes: Sequence[int | str] = (),
    horizon_minutes: int = 0,
    step_minutes: int = STEP_MINUTES,
    default_temp_c: float = DEFAULT_TEMP_C,
    default_rssi_dbm: float = DEFAULT_RSSI_DBM,
) -> PreparedSeries:
    """Resampling riwayat tak beraturan ke grid 15 menit dan lengkapi jadwal mode."""
    if not history:
        raise ValueError("riwayat baterai tidak boleh kosong")
    if step_minutes <= 0:
        raise ValueError("step_minutes harus > 0")

    parsed = [_extract_sample(item) for item in history]
    # Urutkan stabil berdasarkan t_unix, lalu simpan titik terakhir bila t_unix duplikat.
    dedup: dict[int, BatterySample] = {}
    for sample in sorted(parsed, key=lambda s: s.t_unix):
        dedup[sample.t_unix] = sample
    ordered = list(dedup.values())

    last_t = ordered[-1].t_unix
    first_t = ordered[0].t_unix
    step_secs = step_minutes * 60

    if last_t == first_t:
        grid_t = np.array([last_t], dtype=np.int64)
    else:
        n_steps = min(MAX_HISTORY_STEPS, max(2, math.floor((last_t - first_t) / step_secs) + 1))
        grid_t = np.array(
            [last_t - (n_steps - 1 - idx) * step_secs for idx in range(n_steps)],
            dtype=np.int64,
        )

    t_obs = np.array([s.t_unix for s in ordered], dtype=np.float64)
    soc_obs = np.array([s.level_pct for s in ordered], dtype=np.float32)
    grid_f = grid_t.astype(np.float64)

    soc_grid = np.clip(np.interp(grid_f, t_obs, soc_obs), 0.0, 100.0).astype(np.float32)

    temp_pairs = [(s.t_unix, s.temp_c) for s in ordered if s.temp_c is not None]
    if temp_pairs:
        temp_t = np.array([p[0] for p in temp_pairs], dtype=np.float64)
        temp_v = np.array([p[1] for p in temp_pairs], dtype=np.float32)
        temp_grid = np.interp(grid_f, temp_t, temp_v).astype(np.float32)
    else:
        temp_grid = np.full(len(grid_t), default_temp_c, dtype=np.float32)

    rssi_pairs = [(s.t_unix, s.rssi_dbm) for s in ordered if s.rssi_dbm is not None]
    if rssi_pairs:
        rssi_t = np.array([p[0] for p in rssi_pairs], dtype=np.float64)
        rssi_v = np.array([p[1] for p in rssi_pairs], dtype=np.float32)
        rssi_grid = np.interp(grid_f, rssi_t, rssi_v).astype(np.float32)
    else:
        rssi_grid = np.full(len(grid_t), default_rssi_dbm, dtype=np.float32)

    obs_modes = [resolve_mode_name(s.duty_mode) for s in ordered]
    # Untuk setiap slot grid, pilih mode dari observasi terbaru dengan t_unix <= t_slot.
    indices = np.searchsorted(t_obs, grid_f, side="right") - 1
    indices = np.clip(indices, 0, len(obs_modes) - 1)
    past_modes = [obs_modes[int(idx)] for idx in indices]

    if horizon_minutes <= 0:
        horizon_steps = DEFAULT_HORIZON_STEPS
    else:
        horizon_steps = min(MAX_HORIZON_STEPS, max(1, math.ceil(horizon_minutes / step_minutes)))

    if planned_duty_modes:
        resolved_future = [resolve_mode_name(m) for m in planned_duty_modes]
        if len(resolved_future) < horizon_steps:
            resolved_future.extend([resolved_future[-1]] * (horizon_steps - len(resolved_future)))
        else:
            resolved_future = resolved_future[:horizon_steps]
    else:
        resolved_future = [past_modes[-1]] * horizon_steps

    return PreparedSeries(
        last_t_unix=last_t,
        last_soc=float(ordered[-1].level_pct),
        soc=soc_grid,
        temp_c=temp_grid,
        rssi_dbm=rssi_grid,
        past_modes=past_modes,
        future_modes=resolved_future,
    )


class BatteryForecaster:
    """Wrapper inferensi CPU untuk `rafiqalhaa/chronos2-battery-mesh`."""

    def __init__(
        self,
        pipeline: Any,
        model_id: str = MODEL_ID,
        step_minutes: int = STEP_MINUTES,
        cutoff_soc: float = CUTOFF_SOC,
    ) -> None:
        self.pipeline = pipeline
        self.model_id = model_id
        self.step_minutes = step_minutes
        self.cutoff_soc = cutoff_soc

    @classmethod
    def from_pretrained(
        cls,
        model_id: str = MODEL_ID,
        device: str = "cpu",
        step_minutes: int = STEP_MINUTES,
        cutoff_soc: float = CUTOFF_SOC,
    ) -> BatteryForecaster:
        """Muat bobot Chronos-2 fine-tuned (CPU float32) sekali saat server start."""
        import torch
        from chronos import Chronos2Pipeline

        pipeline = Chronos2Pipeline.from_pretrained(
            model_id,
            device_map=device,
            dtype=torch.float32,
        )
        return cls(
            pipeline=pipeline,
            model_id=model_id,
            step_minutes=step_minutes,
            cutoff_soc=cutoff_soc,
        )

    def forecast_prepared(self, prepared: PreparedSeries) -> BatteryForecastResult:
        """Jalankan inferensi probabilistik atas deret yang sudah disiapkan."""
        return self.forecast_prepared_batch([prepared])[0]

    def forecast_prepared_batch(
        self,
        batch: Sequence[PreparedSeries],
    ) -> list[BatteryForecastResult]:
        """Jalankan inferensi batch untuk satu atau lebih pendaki."""
        if not batch:
            return []

        pred_len = len(batch[0].future_modes)
        if any(len(item.future_modes) != pred_len for item in batch):
            raise ValueError("semua item batch wajib memiliki panjang future_modes yang sama")

        model_inputs = []
        for item in batch:
            model_inputs.append(
                {
                    "target": item.soc,
                    "past_covariates": {
                        "temp_c": item.temp_c,
                        "rssi_dbm": item.rssi_dbm,
                        **encode_modes(item.past_modes),
                    },
                    "future_covariates": encode_modes(item.future_modes),
                }
            )

        q_list, _ = self.pipeline.predict_quantiles(
            inputs=model_inputs,
            prediction_length=pred_len,
            quantile_levels=[0.1, 0.5, 0.9],
            batch_size=len(model_inputs),
        )

        outputs: list[BatteryForecastResult] = []
        for q_tensor, item in zip(q_list, batch, strict=True):
            arr = q_tensor.squeeze(0).detach().cpu().numpy()
            if arr.ndim == 2 and arr.shape[1] != 3 and arr.shape[0] == 3:
                arr = arr.T

            p10 = np.minimum.accumulate(np.clip(arr[:, 0], 0.0, item.last_soc)).astype(np.float32)
            p50 = np.minimum.accumulate(np.clip(arr[:, 1], 0.0, item.last_soc)).astype(np.float32)
            p90 = np.minimum.accumulate(np.clip(arr[:, 2], 0.0, item.last_soc)).astype(np.float32)

            # Jaga urutan kuantil p10 <= p50 <= p90 setelah clipping/monotonisasi.
            p50 = np.maximum(p50, p10)
            p90 = np.maximum(p90, p50)

            tte_p10 = compute_tte_minutes(p10, item.last_soc, self.step_minutes, self.cutoff_soc)
            tte_p50 = compute_tte_minutes(p50, item.last_soc, self.step_minutes, self.cutoff_soc)
            tte_p90 = compute_tte_minutes(p90, item.last_soc, self.step_minutes, self.cutoff_soc)

            eta_p10 = round(item.last_t_unix + tte_p10 * 60) if tte_p10 is not None else None
            eta_p50 = round(item.last_t_unix + tte_p50 * 60) if tte_p50 is not None else None
            eta_p90 = round(item.last_t_unix + tte_p90 * 60) if tte_p90 is not None else None

            outputs.append(
                BatteryForecastResult(
                    p10=p10,
                    p50=p50,
                    p90=p90,
                    tte_p10_min=tte_p10,
                    tte_p50_min=tte_p50,
                    tte_p90_min=tte_p90,
                    empty_eta_unix_p10=eta_p10,
                    empty_eta_unix_p50=eta_p50,
                    empty_eta_unix_p90=eta_p90,
                    step_minutes=self.step_minutes,
                    model=self.model_id,
                )
            )
        return outputs

    def forecast_request(self, request: ml_pb2.BatteryRequest) -> BatteryForecastResult:
        """Konversi `BatteryRequest` gRPC menjadi `BatteryForecastResult`."""
        prepared = prepare_series(
            history=request.history,
            planned_duty_modes=list(request.planned_duty_modes),
            horizon_minutes=int(request.horizon_minutes),
            step_minutes=self.step_minutes,
        )
        return self.forecast_prepared(prepared)
