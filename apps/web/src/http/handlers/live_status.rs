use gfc_magma::MagmaHub;
use gfc_magma::overview::overview;
use laravel::prelude::*;
use serde_json::{Value, json};

/// MAGMA status per volcano for the Live page, as published (ADR-0004 §3): level
/// text and its date, the latest VAR recommendation with its date, the
/// source, the fetch time and the staleness flag. `503` until the first answer.
pub async fn index(hub: Inject<MagmaHub>) -> (StatusCode, Json<Value>) {
    let Some(status) = hub.status_date() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "ok": false, "error": "data MAGMA belum tersedia" })),
        );
    };
    let list = hub.volcano_list();
    let var = hub.var();
    let volcanoes = overview(
        &status.data,
        list.as_ref().map(|l| l.data.as_slice()),
        var.as_ref().map(|v| v.data.as_slice()),
    );

    let body = json!({
        "ok": true,
        "mode": status.mode,
        "source": status.source,
        "disclaimer": status.disclaimer,
        "fetched_at": status.fetched_at_unix,
        "stale": status.stale,
        "stale_label": status.stale_label,
        // MAGMA's own term for `level_date` (the endpoint is "Tingkat Aktivitas
        // Gunung Api dan Tanggal Berlaku"); clients print it with the date as-is.
        "labels": { "level_date": "Tanggal berlaku" },
        "recommendations": var.map(|v| json!({
            "fetched_at": v.fetched_at_unix,
            "stale": v.stale,
            "stale_label": v.stale_label,
        })),
        "volcanoes": volcanoes,
    });
    (StatusCode::OK, Json(body))
}
