# Perintah tim GeoForceCare (CLAUDE.md §11). Jalankan `just` untuk daftar resep.
# Shell: bash. Di Windows jalankan dari Git Bash atau WSL2 (docs/adr/0002-lingkungan-pengembangan.md).

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["bash", "-euo", "pipefail", "-c"]

# Tampilkan daftar resep
default:
    @just --list

# Cek Rust >= 1.99, uv sync di ml/, npm ci di apps/web, jalankan PostgreSQL+PostGIS
setup: _rust-version proto
    cd ml && uv sync
    if [ -f apps/web/package.json ]; then cd apps/web && npm ci; else echo "lewati npm ci: apps/web belum dibuat (spike Hari 1)"; fi
    docker compose up -d db

# Jalankan layanan ML (Unix socket) + `laravel dev` di apps/web
dev:
    #!/usr/bin/env bash
    set -euo pipefail
    socket="${GFC_ML_SOCKET:-/tmp/gfc-ml.sock}"
    (cd ml && uv run gfc-ml-server --socket "$socket") &
    ml_pid=$!
    trap 'kill "$ml_pid" 2>/dev/null || true' EXIT
    if [ -d apps/web ]; then
        cd apps/web && laravel dev
    else
        echo "apps/web belum dibuat (spike Hari 1); hanya layanan ML yang berjalan di unix:$socket"
        wait "$ml_pid"
    fi

# Semua test: workspace Rust, apps/web, ML (pytest), Android (unit + vectors), cek silang vektor
test: test-rust test-web test-ml test-android protocol-xcheck

# cargo test --workspace
test-rust:
    cargo test --workspace

# Siapkan DB khusus test `gfc_web_test` + PostGIS (aman diulang). Test apps/web memakai
# `refresh_database()`, yang membuat slot DB `gfc_web_test_N` per test; role DB karena itu
# butuh hak CREATEDB. Pada image postgis bawaan `docker compose`, user `gfc` sudah superuser.
test-db:
    #!/usr/bin/env bash
    set -euo pipefail
    compose="docker compose"
    exists="$($compose exec -T db psql -U gfc -d postgres -tAc "SELECT 1 FROM pg_database WHERE datname='gfc_web_test'")"
    if [ "$exists" != "1" ]; then
        $compose exec -T db createdb -U gfc gfc_web_test
    fi
    $compose exec -T db psql -U gfc -d gfc_web_test -v ON_ERROR_STOP=1 -c "CREATE EXTENSION IF NOT EXISTS postgis"
    # Pastikan role aplikasi boleh membuat slot DB test.
    $compose exec -T db psql -U gfc -d postgres -v ON_ERROR_STOP=1 -c "ALTER ROLE gfc CREATEDB"
    echo "gfc_web_test siap (PostGIS + CREATEDB)."

# Test apps/web (butuh `docker compose up -d db` + `just test-db`, lalu DATABASE_URL ke DB test): skema dimigrasi dulu
test-web:
    if [ -d apps/web ]; then cd apps/web && cargo run -q -- migrate --force && cargo test; else echo "lewati: apps/web belum dibuat"; fi

# pytest layanan ML
test-ml:
    cd ml && uv run pytest

# Test unit Android + test vector lewat UniFFI
test-android:
    if [ -x android/gradlew ]; then cd android && ./gradlew test; else echo "lewati: proyek Android belum dibuat (Hari 2)"; fi

# Format, lint, dan pindai rahasia (harus hijau sebelum commit)
check: check-rust check-ml check-secrets

# cargo fmt --check + clippy -D warnings (semua target)
check-rust:
    cargo fmt --all --check
    cargo clippy --workspace --all-targets -- -D warnings

# ruff check + ruff format --check di ml/ (hanya grup dev: tidak perlu memasang torch)
check-ml:
    cd ml && uv run --only-group dev ruff check
    cd ml && uv run --only-group dev ruff format --check

# Catatan: `gitleaks git` = pengganti `gitleaks detect` sejak v8.19 (detect deprecated).

# Pindai kredensial di SELURUH riwayat Git dengan gitleaks (CLAUDE.md §2.3)
check-secrets:
    gitleaks git --redact --verbose --config .gitleaks.toml .

# Audit dependensi → docs/audits/ (bertanggal)
audit:
    #!/usr/bin/env bash
    set -uo pipefail
    day="$(date -u +%Y-%m-%d)"
    out="docs/audits"
    status=0
    # Buang kode warna ANSI agar berkas audit berupa teks bersih (tanpa escape sequence terminal).
    plain() { sed -E 's/\x1b\[[0-9;]*[A-Za-z]//g'; }
    cargo audit 2>&1 | plain > "$out/$day-cargo-audit.txt" || status=1
    # apps/web punya Cargo.lock sendiri (di luar workspace), jadi diaudit terpisah.
    if [ -f apps/web/Cargo.lock ]; then
        (cd apps/web && cargo audit) 2>&1 | plain > "$out/$day-cargo-audit-web.txt" || status=1
    fi
    cargo deny check licenses advisories 2>&1 | plain > "$out/$day-cargo-deny.txt" || status=1
    (cd ml && uv run pip-audit) 2>&1 | plain > "$out/$day-pip-audit.txt" || status=1
    if [ -f apps/web/package.json ]; then
        (cd apps/web && npm audit) 2>&1 | plain > "$out/$day-npm-audit.txt" || status=1
    fi
    echo "Hasil audit ditulis ke $out/$day-*.txt (status $status)"
    exit "$status"

# Bangkitkan stub gRPC: Rust (build.rs gfc-rpc) + Python (ml/src/gfc/)
proto:
    cargo build -p gfc-rpc
    cd ml && uv run python -m gfc_ml.codegen

# Bangun libgfc_ffi.so untuk Android + binding Kotlin (butuh cargo-ndk & Android NDK)
android-lib:
    cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o android/app/src/main/jniLibs build -p gfc-ffi --release
    cargo run -p gfc-ffi --features bindgen --bin uniffi-bindgen -- generate --library target/aarch64-linux-android/release/libgfc_ffi.so --language kotlin --out-dir android/app/src/main/java --no-format

# Jalankan simulator: `just sim marapi-2023` atau `just sim scenario=marapi-2023`
sim scenario="marapi-2023":
    #!/usr/bin/env bash
    set -euo pipefail
    name="{{ scenario }}"
    name="${name#scenario=}"
    cargo run -p gfc-sim -- --scenario "scenarios/$name/scenario.toml"

# Fuzz decoder milik sendiri, 10 menit (butuh nightly + cargo-fuzz; paling andal di Linux/WSL2)
fuzz:
    cd crates/gfc-protocol && cargo +nightly fuzz run decode_verify -- -max_total_time=600

# Benchmark verifikasi beacon; salin angka TERUKUR ke docs/BENCHMARKS.md
bench:
    cargo bench -p gfc-protocol

# Seed data SIMULASI + jalankan semua untuk demo lokal
demo:
    @echo "just demo belum tersedia: butuh apps/web (Hari 1), gfc-sim (Hari 3), dan seed SIMULASI." >&2
    @exit 1

# Periksa silang test vector dengan implementasi referensi Python independen
protocol-xcheck:
    uv run --no-project --with cryptography python crates/gfc-protocol/reference/beacon_ref.py crates/gfc-protocol/tests/vectors.json

# Bangkitkan ulang test vector emas (HANYA bila protokol sengaja diubah)
gen-vectors:
    cargo run -q -p gfc-protocol --example gen_vectors > crates/gfc-protocol/tests/vectors.json
    @echo "vectors.json dibangkitkan ulang; jalankan 'just test-rust protocol-xcheck' lalu tinjau diff."

# Bangkitkan ulang fixture vektor UniFFI (HANYA bila layout vektor sengaja diubah).
# Fixture memuat kunci P-256 acak, jadi hasilnya tidak bisa direproduksi byte-per-byte.
ffi-vectors:
    cargo test -p gfc-ffi --test cross_lang_vectors -- --ignored generate_cross_language_ffi_vectors
    @echo "fixture UniFFI dibangkitkan ulang; jalankan 'just test-rust' lalu tinjau diff."

_rust-version:
    #!/usr/bin/env bash
    set -euo pipefail
    version="$(rustc --version | awk '{print $2}')"
    major="${version%%.*}"; rest="${version#*.}"; minor="${rest%%.*}"
    if [ "$major" -lt 1 ] || { [ "$major" -eq 1 ] && [ "$minor" -lt 99 ]; }; then
        echo "Rust $version terlalu lama; butuh >= 1.99" >&2
        exit 1
    fi
    echo "Rust $version OK (>= 1.99)"
