#!/usr/bin/env bash
# Smoke test stack deploy/compose.yml: halaman dan endpoint yang dipakai frontend,
# dengan bentuk request yang sama seperti resources/js. Hanya membaca, kecuali
# --write (mendaftarkan 1 trip + 1 alert SIMULASI, butuh GFC_ADMIN_TOKEN di env).
#
#   bash deploy/smoke.sh [BASE_URL] [--write]
#
# BASE_URL bawaan http://localhost:8000; host-nya harus sama dengan APP_URL.
# Tidak pernah memanggil API MAGMA secara langsung, dan tidak mencetak token.
set -u

BASE="http://localhost:8000"
WRITE=0
for arg in "$@"; do
    case "$arg" in
        --write) WRITE=1 ;;
        http://*|https://*) BASE="${arg%/}" ;;
        *) echo "argumen tidak dikenal: $arg" >&2; exit 2 ;;
    esac
done

fail=0
pass=0
TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

# check NAMA METHOD PATH STATUS_YANG_DITERIMA [BODY] [AUTH]
check() {
    local name="$1" method="$2" path="$3" accept="$4" body="${5:-}" auth="${6:-}"
    local args=(-sS -o "$TMP" -w '%{http_code}' -X "$method" -H 'Accept: application/json')
    [ -n "$body" ] && args+=(-H 'Content-Type: application/json' --data "$body")
    [ -n "$auth" ] && args+=(-H "Authorization: Bearer $auth")
    local code
    code="$(curl "${args[@]}" "$BASE$path" 2>/dev/null || echo 000)"
    if [[ " $accept " == *" $code "* ]]; then
        pass=$((pass + 1))
        printf 'OK    %-34s %s\n' "$name" "$code"
    else
        fail=$((fail + 1))
        printf 'GAGAL %-34s %s (diharapkan %s): %s\n' "$name" "$code" "$accept" "$(head -c 200 "$TMP")"
    fi
}

show() { printf '      %s\n' "$(head -c "${1:-300}" "$TMP")"; }

echo "== $BASE"
check "health /up" GET /up "200"
for page in / /live /posko /booking /audit /evaluasi /simulasi; do
    check "halaman $page" GET "$page" "200"
    grep -q 'data-page\|application/json' "$TMP" || { fail=$((fail + 1)); echo "GAGAL halaman $page tanpa data Inertia"; }
done

check "status" GET /api/v1/gfc/status "200"
# 503 = MAGMA belum ada data (benar untuk SIMULASI tanpa poller).
check "live/status" GET /api/v1/gfc/live/status "200 503"
check "audit/log" GET /api/v1/gfc/audit/log "200"
check "alerts/active" GET "/api/v1/gfc/alerts/active?mode=SIMULASI" "200"

# Posko: headcount tanpa gunung terpilih (body sama seperti Posko/Index.tsx).
check "headcount (Posko)" POST /api/v1/gfc/headcount "200" '{"mode":"SIMULASI","waypoints":[]}'
show 200

check "ml/health" GET /api/v1/gfc/ml/health "200 503"
show 300
check "battery/forecast publik" POST /api/v1/gfc/battery/forecast "200" \
    '{"mode":"SIMULASI","history":[{"t_unix":1797090000,"level_pct":80,"duty_mode_name":"Trek"},{"t_unix":1797091800,"level_pct":76,"duty_mode_name":"Trek"}],"planned_duty_mode_names":["Trek"],"horizon_minutes":120}'
grep -o '"model":"[^"]*"' "$TMP" | head -1 | sed 's/^/      /'

# Rute operator tanpa token harus ditolak.
check "trips/register tanpa token" POST /api/v1/gfc/trips/register "401" '{}'
check "alerts/issue tanpa token" POST /api/v1/gfc/alerts/issue "401" '{}'

if [ "$WRITE" = 1 ]; then
    if [ -z "${GFC_ADMIN_TOKEN:-}" ]; then
        echo "--write butuh GFC_ADMIN_TOKEN di environment" >&2
        exit 2
    fi
    now="$(date +%s)"
    epoch=$((now / 900))
    trip="$(od -An -N16 -tu1 /dev/urandom | tr -s ' ' ',' | sed 's/^,//; s/,$//')"
    key="$(od -An -N16 -tu1 /dev/urandom | tr -s ' ' ',' | sed 's/^,//; s/,$//')"
    check "trips/register SIMULASI" POST /api/v1/gfc/trips/register "200" \
        "{\"trip_id\":[$trip],\"device_key\":[$key],\"epoch_start\":$((epoch - 1)),\"epoch_end\":$((epoch + 8)),\"mode\":\"SIMULASI\",\"volcano_code\":\"MAR\"}" \
        "$GFC_ADMIN_TOKEN"
    check "alerts/issue SIMULASI" POST /api/v1/gfc/alerts/issue "200" \
        "{\"alert_id\":\"smoke-$now\",\"mode\":\"SIMULASI\",\"volcano_code\":\"MAR\",\"level_text\":\"[SIMULASI] Level contoh\",\"recommendation_text\":\"[SIMULASI] Teks contoh, bukan rekomendasi resmi.\",\"magma_published_at\":$now,\"ttl_secs\":600,\"zone_ref\":\"smoke\"}" \
        "$GFC_ADMIN_TOKEN"
    check "posko setelah alert" GET /posko "200"
    grep -o '"alert_at":[0-9a-z]*' "$TMP" | head -1 | sed 's/^/      /'
fi

echo "== lulus $pass, gagal $fail"
[ "$fail" = 0 ]
