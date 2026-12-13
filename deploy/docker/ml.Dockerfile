# syntax=docker/dockerfile:1.7
# Layanan ML GFC (ml/, gRPC di Unix socket) untuk deploy/compose.yml.
# Build context = akar repo (stub gRPC dibangkitkan dari proto/gfc/v1/ml.proto).
#   docker compose -f deploy/compose.yml build ml
#
# PyTorch CPU-only sesuai uv.lock. Bobot Chronos-2 (~478 MB) TIDAK dimasukkan ke
# image: diunduh saat start pertama ke volume HF_HOME lalu dipakai ulang.

ARG PYTHON_IMAGE=python:3.12-slim-bookworm
ARG UV_IMAGE=ghcr.io/astral-sh/uv:0.13

FROM ${UV_IMAGE} AS uv

FROM ${PYTHON_IMAGE}
COPY --from=uv /uv /usr/local/bin/uv

ENV UV_LINK_MODE=copy \
    UV_COMPILE_BYTECODE=1 \
    UV_PYTHON_DOWNLOADS=never \
    PYTHONUNBUFFERED=1

WORKDIR /src/ml
# Dependensi dulu (lapisan cache), lalu kode.
COPY ml/pyproject.toml ml/uv.lock ml/.python-version ./
RUN --mount=type=cache,target=/root/.cache/uv \
    uv sync --frozen --no-install-project
COPY proto/ /src/proto/
COPY ml/ ./
RUN --mount=type=cache,target=/root/.cache/uv \
    uv sync --frozen \
    && uv run --frozen python -m gfc_ml.codegen \
    && test -f src/gfc/v1/ml_pb2_grpc.py

ARG GFC_UID=10001
RUN groupadd --system --gid ${GFC_UID} gfc \
    && useradd --system --uid ${GFC_UID} --gid gfc --home-dir /var/lib/gfc-ml --shell /usr/sbin/nologin gfc \
    && install -d -o gfc -g gfc -m 0700 /run/gfc \
    && install -d -o gfc -g gfc /var/lib/gfc-ml/hf

ENV HF_HOME=/var/lib/gfc-ml/hf \
    GFC_ML_SOCKET=/run/gfc/gfc-ml.sock \
    PATH=/src/ml/.venv/bin:$PATH

USER gfc
HEALTHCHECK --interval=15s --timeout=5s --start-period=180s --retries=5 \
    CMD test -S "$GFC_ML_SOCKET" || exit 1
ENTRYPOINT ["gfc-ml-server"]
