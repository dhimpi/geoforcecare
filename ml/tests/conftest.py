"""Pastikan stub gRPC tersedia sebelum test (setara `just proto`)."""

from __future__ import annotations


def pytest_configure(config):
    try:
        import gfc.v1.ml_pb2  # noqa: F401
    except ImportError:
        from gfc_ml.codegen import generate

        generate()
