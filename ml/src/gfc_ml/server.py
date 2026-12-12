"""Server gRPC layanan ML GFC di Unix domain socket (CLAUDE.md §6.6, §9).

Kontrak: proto/gfc/v1/ml.proto. Model dimuat sekali saat start; `Health` melaporkan
model yang aktif. Saat ini melayani `Health` dan `ForecastBattery`
(`rafiqalhaa/chronos2-battery-mesh`); RPC lain tetap `UNIMPLEMENTED` sampai
modulnya diimplementasikan.

Socket hanya bisa diakses pemilik proses (0600); tidak ada port TCP yang dibuka.
"""

from __future__ import annotations

import argparse
import logging
import os
import stat
from concurrent import futures
from typing import NoReturn

import grpc

from gfc_ml.battery import MODEL_ID, BatteryForecaster

try:
    from gfc.v1 import ml_pb2, ml_pb2_grpc
except ImportError as exc:  # pragma: no cover - pesan bantuan untuk setup yang belum lengkap
    raise ImportError(
        "Stub gRPC belum dibangkitkan. Jalankan `just proto` "
        "(atau `uv run python -m gfc_ml.codegen` di folder ml/)."
    ) from exc

# Nilai bawaan sama dengan GFC_ML_SOCKET di .env.example.
DEFAULT_SOCKET = "/tmp/gfc-ml.sock"  # noqa: S108

log = logging.getLogger("gfc_ml.server")


def _abort(context: grpc.ServicerContext | None, code: grpc.StatusCode, message: str) -> NoReturn:
    if context is not None:
        context.abort(code, message)
    raise RuntimeError(f"{code.name}: {message}")


class MlService(ml_pb2_grpc.MlServicer):
    """Implementasi service `gfc.v1.Ml`."""

    def __init__(
        self,
        models: list[str] | None = None,
        battery_forecaster: BatteryForecaster | None = None,
    ) -> None:
        self._battery_forecaster = battery_forecaster
        if models is not None:
            self._models = list(models)
        elif battery_forecaster is not None:
            self._models = [battery_forecaster.model_id]
        else:
            self._models = []

    def Health(self, request, context):  # noqa: N802 - nama metode dari proto
        return ml_pb2.HealthResponse(status="SERVING", models=self._models)

    def ForecastBattery(self, request, context):  # noqa: N802 - nama metode dari proto
        if self._battery_forecaster is None:
            _abort(context, grpc.StatusCode.UNAVAILABLE, "model prakiraan baterai belum dimuat")

        try:
            result = self._battery_forecaster.forecast_request(request)
        except ValueError as exc:
            _abort(context, grpc.StatusCode.INVALID_ARGUMENT, str(exc))

        kwargs: dict[str, object] = {
            "p10": result.p10.tolist(),
            "p50": result.p50.tolist(),
            "p90": result.p90.tolist(),
            "empty_eta_unix_p50": result.empty_eta_unix_p50 or 0,
            "model": result.model,
            "step_minutes": result.step_minutes,
        }
        if result.empty_eta_unix_p10 is not None:
            kwargs["empty_eta_unix_p10"] = result.empty_eta_unix_p10
        if result.empty_eta_unix_p90 is not None:
            kwargs["empty_eta_unix_p90"] = result.empty_eta_unix_p90
        return ml_pb2.BatteryForecast(**kwargs)


def _remove_stale_socket(path: str) -> None:
    """Hapus socket lama sisa proses sebelumnya; tolak menimpa file biasa."""
    try:
        mode = os.stat(path).st_mode
    except FileNotFoundError:
        return
    if not stat.S_ISSOCK(mode):
        raise FileExistsError(f"{path} sudah ada dan bukan socket; tidak dihapus")
    os.unlink(path)


def build_server(
    socket_path: str,
    max_workers: int = 4,
    battery_forecaster: BatteryForecaster | None = None,
) -> grpc.Server:
    """Buat server gRPC yang mendengarkan di `unix:<socket_path>` (belum dijalankan)."""
    server = grpc.server(futures.ThreadPoolExecutor(max_workers=max_workers))
    ml_pb2_grpc.add_MlServicer_to_server(
        MlService(battery_forecaster=battery_forecaster),
        server,
    )
    server.add_insecure_port(f"unix:{socket_path}")
    return server


def _env_flag(name: str, default: bool) -> bool:
    raw = os.environ.get(name)
    if raw is None:
        return default
    return raw.strip().lower() not in {"0", "false", "no", "off"}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Layanan ML GFC (gRPC via Unix socket)")
    parser.add_argument(
        "--socket",
        default=os.environ.get("GFC_ML_SOCKET", DEFAULT_SOCKET),
        help="path Unix domain socket (bawaan: $GFC_ML_SOCKET)",
    )
    parser.add_argument(
        "--model-id",
        default=os.environ.get("GFC_BATTERY_MODEL_ID", MODEL_ID),
        help="ID model Hugging Face atau path lokal Chronos-2 baterai",
    )
    parser.add_argument(
        "--no-load-models",
        action="store_true",
        help="lewati pemuatan model saat startup (server tetap berjalan dalam mode degradasi)",
    )
    parser.add_argument(
        "--require-models",
        action="store_true",
        help="gagalkan startup bila model baterai gagal dimuat",
    )
    args = parser.parse_args(argv)
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s %(message)s")

    load_models = (not args.no_load_models) and _env_flag("GFC_ML_LOAD_MODELS", True)
    require_models = args.require_models or _env_flag("GFC_ML_REQUIRE_MODELS", False)

    battery_forecaster: BatteryForecaster | None = None
    if load_models:
        log.info("Memuat model baterai %s (CPU float32)...", args.model_id)
        try:
            battery_forecaster = BatteryForecaster.from_pretrained(args.model_id, device="cpu")
            log.info("Model baterai siap: %s", battery_forecaster.model_id)
        except Exception:
            if require_models:
                log.exception("Gagal memuat model baterai %s", args.model_id)
                return 1
            log.warning(
                "Gagal memuat model baterai %s; ForecastBattery akan membalas UNAVAILABLE",
                args.model_id,
                exc_info=True,
            )

    _remove_stale_socket(args.socket)
    server = build_server(args.socket, battery_forecaster=battery_forecaster)
    server.start()
    os.chmod(args.socket, 0o600)
    log.info("Layanan ML mendengarkan di unix:%s", args.socket)
    server.wait_for_termination()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
