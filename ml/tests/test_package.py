import importlib

import gfc_ml

SUBMODULES = ["battery", "position", "encounter", "response", "anomaly"]


def test_version():
    assert gfc_ml.__version__ == "0.1.0"


def test_submodules_importable():
    for name in SUBMODULES:
        module = importlib.import_module(f"gfc_ml.{name}")
        assert module.__doc__, f"gfc_ml.{name} wajib punya docstring"
