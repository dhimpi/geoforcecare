import numpy as np
import pytest
import torch

from gfc.v1 import ml_pb2
from gfc_ml.battery import (
    DEFAULT_HORIZON_STEPS,
    DEFAULT_RSSI_DBM,
    DEFAULT_TEMP_C,
    MODE_FEATURES,
    MODEL_ID,
    BatteryForecaster,
    BatterySample,
    compute_tte_minutes,
    prepare_series,
    resolve_mode_name,
)


class FakeChronosPipeline:
    """Pipeline tiruan deterministik agar unit test berjalan cepat dan offline."""

    def __init__(self, drain_per_step_scale: float = 1.0) -> None:
        self.calls: list[dict] = []
        self.drain_per_step_scale = drain_per_step_scale

    def predict_quantiles(self, inputs, prediction_length, quantile_levels, batch_size):
        self.calls.append(
            {
                "inputs": inputs,
                "prediction_length": prediction_length,
                "quantile_levels": quantile_levels,
                "batch_size": batch_size,
            }
        )
        assert quantile_levels == [0.1, 0.5, 0.9]
        outputs = []
        for item in inputs:
            last_soc = float(item["target"][-1])
            fut = item["future_covariates"]
            power = np.asarray(fut["power_tier"], dtype=np.float32)
            # Semakin tinggi power_tier, semakin curam pengurasan per 15 menit.
            drain_step = (0.3 + 2.5 * power) * self.drain_per_step_scale
            cum_drain = np.cumsum(drain_step)
            p50 = np.clip(last_soc - cum_drain, 0.0, last_soc)
            p10 = np.clip(p50 - 3.0, 0.0, last_soc)
            p90 = np.clip(p50 + 3.0, 0.0, last_soc)
            tensor = torch.tensor(np.stack([p10, p50, p90], axis=-1)).unsqueeze(0)
            outputs.append(tensor)
        return outputs, outputs


def test_resolve_mode_name_covers_proto_codes_and_strings():
    expected = {
        0: "Camp",
        1: "Trek",
        2: "Burst",
        3: "Siaga",
        4: "Cadangan",
        5: "Gateway",
    }
    for code, name in expected.items():
        assert resolve_mode_name(code) == name
        assert resolve_mode_name(name.lower()) == name
        assert resolve_mode_name(f" {name.upper()} ") == name
        assert name in MODE_FEATURES

    with pytest.raises(ValueError):
        resolve_mode_name(99)
    with pytest.raises(ValueError):
        resolve_mode_name("invalid")
    with pytest.raises(ValueError):
        resolve_mode_name(True)


def test_prepare_series_resamples_irregular_timestamps_and_defaults():
    t0 = 1_796_860_800
    history = [
        BatterySample(t_unix=t0 + 1800, level_pct=70.0, duty_mode=1),
        BatterySample(t_unix=t0, level_pct=80.0, duty_mode=0, temp_c=14.0),
    ]
    prepared = prepare_series(history, planned_duty_modes=[1, 0], horizon_minutes=45)

    assert prepared.last_t_unix == t0 + 1800
    assert prepared.last_soc == 70.0
    assert len(prepared.soc) == 3
    assert np.allclose(prepared.soc, [80.0, 75.0, 70.0], atol=1e-4)
    assert np.allclose(prepared.temp_c, [14.0, 14.0, 14.0])
    assert np.allclose(prepared.rssi_dbm, [DEFAULT_RSSI_DBM] * 3)
    assert prepared.past_modes == ["Camp", "Camp", "Trek"]
    # horizon 45 menit -> 3 langkah; mode ke-3 dipad dengan mode terakhir ("Camp")
    assert prepared.future_modes == ["Trek", "Camp", "Camp"]


def test_prepare_series_single_point_uses_defaults():
    t0 = 1_796_860_800
    prepared = prepare_series([{"t_unix": t0, "level_pct": 92.0, "duty_mode": 3}])

    assert len(prepared.soc) == 1
    assert prepared.soc[0] == 92.0
    assert prepared.temp_c[0] == DEFAULT_TEMP_C
    assert prepared.rssi_dbm[0] == DEFAULT_RSSI_DBM
    assert prepared.past_modes == ["Siaga"]
    assert len(prepared.future_modes) == DEFAULT_HORIZON_STEPS
    assert all(mode == "Siaga" for mode in prepared.future_modes)


def test_prepare_series_rejects_empty_or_non_finite():
    with pytest.raises(ValueError):
        prepare_series([])
    with pytest.raises(ValueError):
        prepare_series([BatterySample(t_unix=100, level_pct=float("nan"), duty_mode=0)])
    with pytest.raises(ValueError):
        prepare_series([BatterySample(t_unix=-1, level_pct=50.0, duty_mode=0)])


def test_compute_tte_minutes_interpolates_cutoff():
    curve = np.array([20.0, 10.0, 2.0, 0.0], dtype=np.float32)
    # Ambang 5.0 dicapai antara indeks 1 (10.0) dan 2 (2.0): 2 + (10-5)/(10-2) = 2.625 * 15 = 39.4
    assert compute_tte_minutes(curve, last_soc=30.0, step_minutes=15, cutoff_soc=5.0) == 39.4
    assert compute_tte_minutes(np.array([50.0, 40.0]), last_soc=60.0) is None
    assert compute_tte_minutes(np.array([3.0, 1.0]), last_soc=4.0) == 0.0


def test_forecaster_counterfactual_duty_modes_and_proto_conversion():
    pipeline = FakeChronosPipeline()
    forecaster = BatteryForecaster(pipeline=pipeline, model_id=MODEL_ID)

    t0 = 1_796_860_800
    history = [
        ml_pb2.BatteryPoint(
            t_unix=t0 + i * 900,
            level_pct=45.0 - i * 0.5,
            duty_mode=ml_pb2.DUTY_MODE_TREK,
            temp_c=12.0,
            rssi_dbm=-78.0,
        )
        for i in range(10)
    ]

    # Skenario T6: Bandingkan mode hemat (Cadangan) vs boros (Burst) pada horizon 12 jam.
    req_cadangan = ml_pb2.BatteryRequest(
        trip_id="trip-t6",
        history=history,
        planned_duty_modes=[ml_pb2.DUTY_MODE_CADANGAN],
        horizon_minutes=720,
    )
    req_burst = ml_pb2.BatteryRequest(
        trip_id="trip-t6",
        history=history,
        planned_duty_modes=[ml_pb2.DUTY_MODE_BURST],
        horizon_minutes=720,
    )

    res_cadangan = forecaster.forecast_request(req_cadangan)
    res_burst = forecaster.forecast_request(req_burst)

    assert res_cadangan.model == MODEL_ID
    assert res_cadangan.step_minutes == 15
    assert len(res_cadangan.p50) == 48
    assert np.all(res_cadangan.p10 <= res_cadangan.p50)
    assert np.all(res_cadangan.p50 <= res_cadangan.p90)
    assert res_cadangan.p50[-1] > res_burst.p50[-1]
    assert res_burst.empty_eta_unix_p50 is not None
    assert res_burst.empty_eta_unix_p50 > history[-1].t_unix


def test_forecaster_handles_three_step_horizon_without_transposing():
    pipeline = FakeChronosPipeline()
    forecaster = BatteryForecaster(pipeline=pipeline, model_id=MODEL_ID)
    req = ml_pb2.BatteryRequest(
        trip_id="trip-3step",
        history=[ml_pb2.BatteryPoint(t_unix=1_796_860_800, level_pct=80.0, duty_mode=1)],
        planned_duty_modes=[1, 1, 0],
        horizon_minutes=45,
    )
    res = forecaster.forecast_request(req)
    assert len(res.p50) == 3
    assert np.all(res.p10 <= res.p50)
    assert np.all(res.p50 <= res.p90)


def test_real_chronos2_battery_mesh_counterfactual_when_cached():
    from chronos import Chronos2Pipeline

    try:
        pipeline = Chronos2Pipeline.from_pretrained(
            MODEL_ID,
            device_map="cpu",
            dtype=torch.float32,
            local_files_only=True,
        )
    except OSError:
        pytest.skip(f"Model {MODEL_ID} belum di-cache secara lokal")

    forecaster = BatteryForecaster(pipeline=pipeline, model_id=MODEL_ID)
    t0 = 1_796_860_800
    history = [
        ml_pb2.BatteryPoint(
            t_unix=t0 + i * 900,
            level_pct=60.0 - i * 0.6,
            duty_mode=ml_pb2.DUTY_MODE_TREK,
            temp_c=14.0,
            rssi_dbm=-76.0,
        )
        for i in range(32)
    ]

    camp = forecaster.forecast_request(
        ml_pb2.BatteryRequest(
            trip_id="trip-real-t6",
            history=history,
            planned_duty_modes=[ml_pb2.DUTY_MODE_CAMP],
            horizon_minutes=720,
        )
    )
    burst = forecaster.forecast_request(
        ml_pb2.BatteryRequest(
            trip_id="trip-real-t6",
            history=history,
            planned_duty_modes=[ml_pb2.DUTY_MODE_BURST],
            horizon_minutes=720,
        )
    )

    assert len(camp.p50) == 48
    assert np.all(camp.p10 <= camp.p50)
    assert np.all(camp.p50 <= camp.p90)
    assert camp.p50[-1] > burst.p50[-1]
    assert burst.empty_eta_unix_p50 is not None
