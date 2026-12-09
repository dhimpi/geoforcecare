"""Server gRPC layanan ML GFC di Unix domain socket (CLAUDE.md §6.6, §9).

Kontrak: proto/gfc/v1/ml.proto. Model dimuat sekali saat start; `Health` melaporkan model yang
aktif. Kerangka 9 Des: hanya `Health` yang diimplementasikan -- RPC lain otomatis membalas
UNIMPLEMENTED (perilaku bawaan servicer hasil generate) sampai modulnya selesai.

Socket hanya bisa diakses pemilik proses (0600); tidak ada port TCP yang dibuka.
"""

from __future__ import annotations

import argparse
import logging
import os
import stat
from concurrent import futures

import grpc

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


class MlService(ml_pb2_grpc.MlServicer):
    """Implementasi service `gfc.v1.Ml`."""

    def __init__(self, models: list[str] | None = None) -> None:
        # Nama model yang benar-benar dimuat saat start (kosong di kerangka).
        self._models = list(models or [])

    def Health(self, request, context):  # noqa: N802 - nama metode dari proto
        return ml_pb2.HealthResponse(status="SERVING", models=self._models)


def _remove_stale_socket(path: str) -> None:
    """Hapus socket lama sisa proses sebelumnya; tolak menimpa file biasa."""
    try:
        mode = os.stat(path).st_mode
    except FileNotFoundError:
        return
    if not stat.S_ISSOCK(mode):
        raise FileExistsError(f"{path} sudah ada dan bukan socket; tidak dihapus")
    os.unlink(path)


def build_server(socket_path: str, max_workers: int = 4) -> grpc.Server:
    """Buat server gRPC yang mendengarkan di `unix:<socket_path>` (belum dijalankan)."""
    server = grpc.server(futures.ThreadPoolExecutor(max_workers=max_workers))
    ml_pb2_grpc.add_MlServicer_to_server(MlService(), server)
    server.add_insecure_port(f"unix:{socket_path}")
    return server


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Layanan ML GFC (gRPC via Unix socket)")
    parser.add_argument(
        "--socket",
        default=os.environ.get("GFC_ML_SOCKET", DEFAULT_SOCKET),
        help="path Unix domain socket (bawaan: $GFC_ML_SOCKET)",
    )
    args = parser.parse_args(argv)
    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(levelname)s %(name)s %(message)s")

    _remove_stale_socket(args.socket)
    server = build_server(args.socket)
    server.start()
    os.chmod(args.socket, 0o600)
    log.info("Layanan ML mendengarkan di unix:%s", args.socket)
    server.wait_for_termination()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
