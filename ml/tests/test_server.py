import sys
import uuid
from pathlib import Path

import grpc
import pytest

from gfc.v1 import ml_pb2, ml_pb2_grpc
from gfc_ml.server import MlService, build_server


def test_health_direct():
    response = MlService(models=["contoh"]).Health(ml_pb2.HealthRequest(), context=None)
    assert response.status == "SERVING"
    assert list(response.models) == ["contoh"]


@pytest.mark.skipif(sys.platform == "win32", reason="Unix domain socket: jalankan di Linux/WSL2")
def test_health_over_unix_socket(tmp_path: Path):
    socket_path = tmp_path / f"gfc-ml-{uuid.uuid4().hex[:8]}.sock"
    server = build_server(str(socket_path))
    server.start()
    try:
        with grpc.insecure_channel(f"unix:{socket_path}") as channel:
            stub = ml_pb2_grpc.MlStub(channel)
            assert stub.Health(ml_pb2.HealthRequest(), timeout=5).status == "SERVING"
            with pytest.raises(grpc.RpcError) as err:
                stub.ForecastBattery(ml_pb2.BatteryRequest(), timeout=5)
            assert err.value.code() == grpc.StatusCode.UNIMPLEMENTED
    finally:
        server.stop(grace=None)
