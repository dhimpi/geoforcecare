use gfc_magma::MagmaHub;
use gfc_magma::cap::{CapAlert, CapEntryKind, LatLon};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

use std::time::{SystemTime, UNIX_EPOCH};

use gfc_exposure::OperationalMode;
use gfc_trust::alert::AlertMode;

use crate::config::services::TrustAnchors;
use crate::http::handlers::{gfc, live_status};
use crate::repositories::{alerts, mode_str, observations};
use crate::sar_priority::{self, Responder};

// Presentation layer only: these handlers read what the backend already keeps
// (MAGMA hub, ledger, transparency log) and hand it to the Inertia pages in the
// shape the components expect. No domain rule is re-implemented here.

pub async fn live(hub: Inject<MagmaHub>) -> Page {
    let (status, Json(body)) = live_status::index(hub.clone()).await;
    let available = status.is_success();

    let mode = body
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("SIMULASI")
        .to_owned();
    let source = body
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("MAGMA Indonesia, PVMBG");
    let fetched_at = body.get("fetched_at").cloned().unwrap_or(Value::Null);
    let stale = body.get("stale").cloned().unwrap_or(json!(true));

    let volcanoes: Vec<Value> = body
        .get("volcanoes")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(volcano_props).collect())
        .unwrap_or_default();

    let status_note = if available {
        None
    } else {
        Some(
            body.get("error")
                .and_then(Value::as_str)
                .unwrap_or("Data MAGMA belum tersedia")
                .to_owned(),
        )
    };

    let (cap, ven, ven_error) = cap_props(&hub).await;

    inertia::render(
        "Live/Index",
        props! {
            mode => mode,
            source => source,
            fetchedAt => fetched_at,
            stale => stale,
            statusNote => status_note,
            volcanoes => volcanoes,
            cap => cap,
            capError => Value::Null,
            ven => ven,
            venError => ven_error,
        },
    )
}

/// One volcano row, renamed for the page. Texts stay exactly as MAGMA wrote them.
///
/// ADR-0004 §3.1–3.2: the level's date ("tanggal berlaku", from `status-date`)
/// and the recommendation's publication date ("tanggal terbit", from VAR) are
/// different facts and are never merged into one field.
fn volcano_props(row: &Value) -> Value {
    let recommendation = row.get("recommendation");

    json!({
        "code": row.get("code").cloned().unwrap_or(Value::Null),
        "name": row.get("name").cloned().unwrap_or(Value::Null),
        "latitude": row.get("latitude").cloned().unwrap_or(Value::Null),
        "longitude": row.get("longitude").cloned().unwrap_or(Value::Null),
        "levelRank": row.get("level").cloned().unwrap_or(Value::Null),
        "levelText": row.get("level_text").cloned().unwrap_or(Value::Null),
        "levelDate": row.get("level_date").cloned().unwrap_or(Value::Null),
        "recommendationText": recommendation
            .and_then(|r| r.get("text"))
            .cloned()
            .unwrap_or(Value::Null),
        "recommendationKind": recommendation
            .and_then(|r| r.get("kind"))
            .cloned()
            .unwrap_or(Value::Null),
        "recommendationPublished": recommendation
            .and_then(|r| r.get("published"))
            .cloned()
            .unwrap_or(Value::Null),
        "recommendationNoticeNumber": recommendation
            .and_then(|r| r.get("notice_number"))
            .cloned()
            .unwrap_or(Value::Null),
        "needsVerification": row
            .get("needs_verification")
            .cloned()
            .unwrap_or(json!(false)),
    })
}

async fn cap_props(hub: &MagmaHub) -> (Value, Value, Option<String>) {
    let feed = hub.cap_feed();
    let cap = match &feed {
        Some(attributed) => json!({
            "updated": &attributed.data.updated,
            "fetchedAt": attributed.fetched_at_unix,
            "ageSecs": 0,
            "stale": attributed.stale,
            "warning": Value::Null,
            "entries": attributed.data.entries.iter().map(|entry| json!({
                "id": &entry.id,
                "kind": match &entry.kind {
                    CapEntryKind::Ven { .. } => "VEN",
                    CapEntryKind::Vona { .. } => "VONA",
                    CapEntryKind::Other => "OTHER",
                },
                "title": &entry.title,
                "updated": &entry.updated,
                "summary": &entry.summary,
                "link": &entry.link,
            })).collect::<Vec<_>>(),
        }),
        None => Value::Null,
    };

    let latest_ven = feed.as_ref().and_then(|attributed| {
        attributed.data.entries.iter().find_map(|entry| match &entry.kind {
            CapEntryKind::Ven { uuid } => Some(uuid.clone()),
            CapEntryKind::Vona { .. } | CapEntryKind::Other => None,
        })
    });

    let Some(uuid) = latest_ven else {
        return (cap, Value::Null, None);
    };

    match hub.cap_alert(&uuid).await {
        Ok(alert) => (cap, alert_props(&alert.data, alert.fetched_at_unix), None),
        Err(error) => (cap, Value::Null, Some(error.to_string())),
    }
}

/// CAP VEN alert as page props, including its official hazard polygons as GeoJSON.
fn alert_props(alert: &CapAlert, fetched_at_unix: u64) -> Value {
    let mut features = Vec::new();
    for area in &alert.areas {
        for ring in &area.polygons {
            let coordinates: Vec<[f64; 2]> = ring.iter().map(lon_lat).collect();
            features.push(json!({
                "type": "Feature",
                "properties": { "area": area.area_desc },
                "geometry": { "type": "Polygon", "coordinates": [coordinates] },
            }));
        }
    }

    let areas: Vec<Value> = alert
        .areas
        .iter()
        .map(|area| {
            json!({
                "description": &area.area_desc,
                "polygons": area.polygons.len(),
            })
        })
        .collect();

    json!({
        "identifier": &alert.identifier,
        "headline": &alert.headline,
        "sent": &alert.sent,
        "effective": &alert.effective,
        "expires": &alert.expires,
        "alertLevel": &alert.alert_level,
        "instruction": &alert.instruction,
        "description": &alert.description,
        "web": &alert.web,
        "senderName": &alert.sender_name,
        "fetchedAt": fetched_at_unix,
        "areas": areas,
        "zones": { "type": "FeatureCollection", "features": features },
    })
}

fn lon_lat(point: &LatLon) -> [f64; 2] {
    [point.lon, point.lat]
}

pub async fn audit(anchors: Inject<TrustAnchors>) -> Page {
    let mode = mode_str(anchors.operating_mode);
    let (status, Json(body)) = gfc::audit_log(anchors).await;
    let available = status.is_success();

    let audit = if available { body.clone() } else { Value::Null };
    let audit_error = if available {
        None
    } else {
        Some(
            body.get("error")
                .and_then(Value::as_str)
                .unwrap_or("Log audit belum tersedia")
                .to_owned(),
        )
    };

    inertia::render(
        "Audit/Index",
        props! {
            mode => mode,
            audit => audit,
            auditError => audit_error,
        },
    )
}

pub async fn posko(hub: Inject<MagmaHub>, anchors: Inject<TrustAnchors>) -> Page {
    let (mode, volcanoes) = console_snapshot(hub.clone()).await;

    // The SAR list reads the ledger in the server's operating mode only (never
    // the query or body). If that mode is not the one the page is labelled
    // with, or the ledger cannot be read, the list is left out: the page then
    // shows its "waiting" note instead of a false "no non-responder".
    let operating_mode = anchors.operating_mode;
    let sar = if mode == mode_str(operating_mode) {
        posko_responders(operating_mode).await
    } else {
        tracing::warn!(
            page_mode = %mode,
            operating_mode = mode_str(operating_mode),
            "posko: page mode differs from operating mode; SAR list omitted"
        );
        None
    };

    match sar {
        Some((responders, alert_at)) => inertia::render(
            "Posko/Index",
            props! {
                mode => mode,
                volcanoes => volcanoes,
                responders => responders,
                alert_at => alert_at,
                heuristic => true,
            },
        ),
        None => inertia::render(
            "Posko/Index",
            props! {
                mode => mode,
                volcanoes => volcanoes,
            },
        ),
    }
}

/// Non-responder list and the signing time of the latest active alert, both in
/// one mode. `None` when the ledger could not be read.
async fn posko_responders(mode: OperationalMode) -> Option<(Vec<Responder>, Option<u64>)> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let alert_mode = match mode {
        OperationalMode::Live => AlertMode::Live,
        OperationalMode::Simulasi => AlertMode::Simulasi,
    };

    let rows = match observations::current_responders(mode).await {
        Ok(rows) => rows,
        Err(error) => {
            tracing::error!(%error, "posko: presence_current could not be read");
            return None;
        }
    };
    let alert_at = match alerts::list_active(alert_mode, None, now).await {
        Ok(active) => active.first().map(|alert| alert.gfc_signed_at),
        Err(error) => {
            tracing::error!(%error, "posko: active alerts could not be read");
            return None;
        }
    };

    Some((sar_priority::non_responders(&rows, alert_at, now), alert_at))
}

pub async fn booking(hub: Inject<MagmaHub>) -> Page {
    let (mode, volcanoes) = console_snapshot(hub.clone()).await;
    inertia::render(
        "Booking/Index",
        props! {
            mode => mode,
            volcanoes => volcanoes,
        },
    )
}

/// Mode and volcano rows for the console pages that do not read MAGMA directly.
/// The data comes from the same MagmaHub snapshot as `/live`, so the pages never
/// invent a mountain or a mode.
async fn console_snapshot(hub: Inject<MagmaHub>) -> (String, Vec<Value>) {
    let (_status, Json(body)) = live_status::index(hub).await;
    let mode = body
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("SIMULASI")
        .to_owned();
    let volcanoes = body
        .get("volcanoes")
        .and_then(Value::as_array)
        .map(|rows| rows.iter().map(volcano_props).collect())
        .unwrap_or_default();
    (mode, volcanoes)
}

pub async fn evaluasi(anchors: Inject<TrustAnchors>) -> Page {
    let mode = mode_str(anchors.operating_mode);
    inertia::render("Evaluasi/Index", props! { mode => mode })
}

pub async fn simulasi(anchors: Inject<TrustAnchors>) -> Page {
    let mode = mode_str(anchors.operating_mode);
    inertia::render("Simulasi/Index", props! { mode => mode })
}
