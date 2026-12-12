import sys
import uuid
from pathlib import Path

import grpc
import pytest

from gfc.v1 import ml_pb2, ml_pb2_grpc
from gfc_ml.battery import MODEL_ID, BatteryForecaster
from gfc_ml.server import MlService, build_server
from test_battery import FakeChronosPipeline


def test_health_direct():
    response = MlService(models=["contoh"]).Health(ml_pb2.HealthRequest(), context=None)
    assert response.status == "SERVING"
    assert list(response.models) == ["contoh"]


def test_forecast_battery_direct_with_fake_pipeline():
    forecaster = BatteryForecaster(pipeline=FakeChronosPipeline(), model_id=MODEL_ID)
    service = MlService(battery_forecaster=forecaster)

    health = service.Health(ml_pb2.HealthRequest(), context=None)
    assert list(health.models) == [MODEL_ID]

    req = ml_pb2.BatteryRequest(
        trip_id="trip-uji",
        history=[
            ml_pb2.BatteryPoint(
                t_unix=1_796_860_800,
                level_pct=60.0,
                duty_mode=ml_pb2.DUTY_MODE_TREK,
                temp_c=13.5,
                rssi_dbm=-76.0,
            ),
            ml_pb2.BatteryPoint(
                t_unix=1_796_861_700,
                level_pct=58.0,
                duty_mode=ml_pb2.DUTY_MODE_TREK,
            ),
        ],
        planned_duty_modes=[ml_pb2.DUTY_MODE_BURST],
        horizon_minutes=720,
    )
    reply = service.ForecastBattery(req, context=None)
    assert reply.model == MODEL_ID
    assert reply.step_minutes == 15
    assert len(reply.p50) == 48
    assert reply.empty_eta_unix_p50 > 1_796_861_700


def test_forecast_battery_direct_without_model_raises():
    service = MlService()
    with pytest.raises(RuntimeError, match="UNAVAILABLE"):
        service.ForecastBattery(ml_pb2.BatteryRequest(), context=None)


@pytest.mark.skipif(sys.platform == "win32", reason="Unix domain socket: jalankan di Linux/WSL2")
def test_health_and_forecast_over_unix_socket(tmp_path: Path):
    socket_path = tmp_path / f"gfc-ml-{uuid.uuid4().hex[:8]}.sock"
    forecaster = BatteryForecaster(pipeline=FakeChronosPipeline(), model_id=MODEL_ID)
    server = build_server(str(socket_path), battery_forecaster=forecaster)
    server.start()
    try:
        with grpc.insecure_channel(f"unix:{socket_path}") as channel:
            stub = ml_pb2_grpc.MlStub(channel)
            health = stub.Health(ml_pb2.HealthRequest(), timeout=5)
            assert health.status == "SERVING"
            assert list(health.models) == [MODEL_ID]

            reply = stub.ForecastBattery(
                ml_pb2.BatteryRequest(
                    trip_id="trip-uds",
                    history=[
                        ml_pb2.BatteryPoint(t_unix=1_796_860_800, level_pct=55.0, duty_mode=1)
                    ],
                    planned_duty_modes=[2],
                    horizon_minutes=180,
                ),
                timeout=5,
            )
            assert reply.model == MODEL_ID
            assert len(reply.p50) == 12

            with pytest.raises(grpc.RpcError) as bad_req:
                stub.ForecastBattery(ml_pb2.BatteryRequest(trip_id="empty"), timeout=5)
            assert bad_req.value.code() == grpc.StatusCode.INVALID_ARGUMENT

            with pytest.raises(grpc.RpcError) as err:
                stub.EstimatePositions(ml_pb2.PositionRequest(), timeout=5)
            assert err.value.code() == grpc.StatusCode.UNIMPLEMENTED
    finally:
        server.stop(grace=None)
