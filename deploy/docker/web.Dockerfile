# syntax=docker/dockerfile:1.7
# Server web GFC (apps/web, Laravel Rust) untuk deploy/compose.yml.
# Build context = akar repo (apps/web memakai path dependency ke crates/ dan proto/).
#   docker compose -f deploy/compose.yml build web
#
# Tiga tahap: aset frontend (Node), biner rilis (Rust), runtime kecil (Debian slim).
# Semua image dasar open source: node (MIT), rust (MIT/Apache-2.0), debian.

ARG NODE_IMAGE=node:22-bookworm-slim
ARG RUST_IMAGE=rust:1-bookworm
ARG RUNTIME_IMAGE=debian:bookworm-slim

# --- 1. Aset frontend -> apps/web/public/build ---------------------------------
FROM ${NODE_IMAGE} AS assets
WORKDIR /src/apps/web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY apps/web/ ./
# URL APK dibaca saat build; kosong = tautan rilis bawaan di Welcome.tsx.
ARG VITE_APK_HIKER_URL=
ARG VITE_APK_KRB_URL=
ENV VITE_APK_HIKER_URL=${VITE_APK_HIKER_URL} VITE_APK_KRB_URL=${VITE_APK_KRB_URL}
RUN npm run build

# --- 2. Biner rilis ---------------------------------------------------------------
FROM ${RUST_IMAGE} AS build
WORKDIR /src
# rust-toolchain.toml sengaja tidak ikut (.dockerignore): file itu meminta target
# Android yang tidak dibutuhkan server. Versi Rust image harus >= 1.99.
COPY crates/ crates/
COPY proto/ proto/
COPY Cargo.toml Cargo.lock ./
COPY apps/web/ apps/web/
WORKDIR /src/apps/web
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/apps/web/target \
    rustc --version \
    && cargo build --release --locked \
    && install -D -m 0755 target/release/backend-rust /out/gfc-web

# --- 3. Runtime ---------------------------------------------------------------------
FROM ${RUNTIME_IMAGE} AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*

# UID/GID sama dengan image ML: socket ML dibuat 0600, jadi hanya user yang sama
# yang boleh tersambung.
ARG GFC_UID=10001
RUN groupadd --system --gid ${GFC_UID} gfc \
    && useradd --system --uid ${GFC_UID} --gid gfc --home-dir /app --shell /usr/sbin/nologin gfc \
    && install -d -o gfc -g gfc -m 0700 /run/gfc /var/lib/gfc

WORKDIR /app
# Yang dibaca aplikasi saat jalan (docs Laravel Rust: deployment.md).
COPY --from=build /out/gfc-web /app/gfc-web
COPY --from=assets /src/apps/web/public /app/public
COPY apps/web/resources/views /app/resources/views
RUN install -d -o gfc -g gfc /app/storage/app /app/storage/logs

ENV APP_ENV=production \
    APP_DEBUG=false \
    LOG_CHANNEL=stderr \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    GFC_ML_SOCKET=/run/gfc/gfc-ml.sock \
    MAGMA_TOKEN_STATE_PATH=/var/lib/gfc/magma_token.json \
    MAGMA_CACHE_DIR=/var/lib/gfc/magma_cache

USER gfc
EXPOSE 8000
# Laravel Rust menolak Host selain host APP_URL di production, jadi health check
# memakai host itu.
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s --retries=5 \
    CMD host="$(printf '%s' "$APP_URL" | sed -E 's#^[a-zA-Z]+://([^/:]+).*#\1#')"; \
        curl -fsS -H "Host: ${host:-localhost}" http://127.0.0.1:8000/up >/dev/null || exit 1
ENTRYPOINT ["/app/gfc-web"]
