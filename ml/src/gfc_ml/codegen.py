"""Bangkitkan stub gRPC Python dari proto/gfc/v1/ml.proto.

Dipanggil oleh `just proto` (dan otomatis oleh tests/conftest.py bila stub belum ada).
Keluaran: paket `gfc.v1` (ml_pb2.py, ml_pb2.pyi, ml_pb2_grpc.py) di ml/src/gfc/ -- gitignored,
karena satu-satunya sumber kebenaran kontrak adalah file .proto.
"""

from __future__ import annotations

import importlib
from pathlib import Path

ML_ROOT = Path(__file__).resolve().parents[2]
REPO_ROOT = ML_ROOT.parent
PROTO_ROOT = REPO_ROOT / "proto"
PROTO_FILE = PROTO_ROOT / "gfc" / "v1" / "ml.proto"
OUT_DIR = ML_ROOT / "src"


def generate() -> None:
    """Jalankan protoc (dari grpcio-tools) dan tulis stub ke ml/src/gfc/v1/."""
    import grpc_tools  # dev dependency (grpcio-tools)
    from grpc_tools import protoc

    well_known = Path(grpc_tools.__file__).parent / "_proto"
    args = [
        "grpc_tools.protoc",
        f"-I{PROTO_ROOT}",
        f"-I{well_known}",
        f"--python_out={OUT_DIR}",
        f"--pyi_out={OUT_DIR}",
        f"--grpc_python_out={OUT_DIR}",
        str(PROTO_FILE),
    ]
    if protoc.main(args) != 0:
        raise RuntimeError(f"protoc gagal untuk {PROTO_FILE}")
    for package in (OUT_DIR / "gfc", OUT_DIR / "gfc" / "v1"):
        (package / "__init__.py").touch()
    importlib.invalidate_caches()


if __name__ == "__main__":
    generate()
    print(f"Stub gRPC ditulis ke {OUT_DIR / 'gfc' / 'v1'}")
