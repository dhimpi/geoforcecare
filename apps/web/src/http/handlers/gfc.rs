use gfc_ledger::ingest::{BundleUpload, NoopTrailLocator, PresenceLedger, TripIndex};
use gfc_protocol::reassemble_ews_fragments;
use gfc_trust::cert::{DeviceCert, ED25519_KEY_LEN, Ed25519Signer, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use gfc_exposure::headcount::{PresenceSnapshot, headcount};
use gfc_exposure::route::check_route_exposure;
use gfc_exposure::zone::OfficialZone;
use gfc_exposure::{LatLon, OperationalMode};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

const MAX_WAYPOINTS: usize = 1000;

#[laravel::input]
#[derive(Debug)]
pub struct WaypointInput {
    pub lat: f64,
    pub lon: f64,
}

#[laravel::input]
#[derive(Debug)]
pub struct BookingCheckRequest {
    pub mode: Option<String>,
    pub volcano_code: Option<String>,
    pub recommendation_text: Option<String>,
    pub waypoints: Vec<WaypointInput>,
}

#[derive(Debug, Serialize)]
pub struct BookingCheckResponse {
    pub mode: OperationalMode,
    pub blocked_by_active_zone: bool,
    pub intersecting_zone_count: usize,
    pub manual_review_count: usize,
    pub recommendation_text: String,
    pub needs_manual_verification: bool,
}

fn resolve_mode(raw: Option<&str>) -> Result<OperationalMode, &'static str> {
    match raw.map(str::trim).map(str::to_ascii_uppercase).as_deref() {
        None | Some("") | Some("LIVE") => Ok(OperationalMode::Live),
        Some("SIMULASI") | Some("SIMULATION") => Ok(OperationalMode::Simulasi),
        Some(_) => Err("invalid operational mode; expected LIVE or SIMULASI"),
    }
}

fn parse_waypoints(waypoints: &[WaypointInput]) -> Result<Vec<LatLon>, &'static str> {
    if waypoints.len() > MAX_WAYPOINTS {
        return Err("too many waypoints; maximum allowed is 1000");
    }

    let mut points = Vec::with_capacity(waypoints.len());
    for wp in waypoints {
        if !wp.lat.is_finite() || !wp.lon.is_finite() {
            return Err("waypoint coordinates must be finite numbers");
        }
        if !(-90.0..=90.0).contains(&wp.lat) || !(-180.0..=180.0).contains(&wp.lon) {
            return Err("waypoint coordinate out of valid geographic range");
        }
        match LatLon::new(wp.lat, wp.lon) {
            Ok(pt) => points.push(pt),
            Err(_) => return Err("invalid waypoint coordinate"),
        }
    }

    Ok(points)
}

fn default_crater() -> LatLon {
    LatLon::new(-0.3808, 100.4736).unwrap_or(LatLon {
        lat: -0.3808,
        lon: 100.4736,
    })
}

pub async fn status() -> Json<serde_json::Value> {
    Json(json!({
        "service": "geoforcecare-backend",
        "crates": [
            "gfc-protocol",
            "gfc-trust",
            "gfc-ledger",
            "gfc-exposure",
            "gfc-magma",
            "gfc-rpc",
            "gfc-sim"
        ],
        "mode_isolation": ["LIVE", "SIMULASI"]
    }))
}

pub async fn check_booking(Json(payload): Json<BookingCheckRequest>) -> Json<serde_json::Value> {
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "error": msg
            }));
        }
    };

    let points = match parse_waypoints(&payload.waypoints) {
        Ok(pts) => pts,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "mode": mode,
                "error": msg
            }));
        }
    };

    let volcano_code = payload.volcano_code.unwrap_or_else(|| "MAR".to_owned());
    let recommendation_text = payload.recommendation_text.unwrap_or_else(|| {
        "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek)."
            .to_owned()
    });

    let zone = OfficialZone::from_magma_recommendation(
        "zone-active-primary",
        volcano_code,
        mode,
        "MAGMA Indonesia, PVMBG",
        1_796_860_000,
        default_crater(),
        recommendation_text.clone(),
    );
    let needs_manual_verification = zone.needs_manual_verification();

    match check_route_exposure(&points, &[zone], mode) {
        Ok(report) => Json(json!(BookingCheckResponse {
            mode: report.mode,
            blocked_by_active_zone: report.blocked_by_active_zone,
            intersecting_zone_count: report.intersecting_zones.len(),
            manual_review_count: report.manual_review_zones.len(),
            recommendation_text,
            needs_manual_verification,
        })),
        Err(_) => Json(json!({
            "ok": false,
            "mode": mode,
            "error": "route exposure evaluation failed",
            "recommendation_text": recommendation_text,
            "needs_manual_verification": needs_manual_verification
        })),
    }
}

pub async fn sample_headcount(Json(payload): Json<BookingCheckRequest>) -> Json<serde_json::Value> {
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "error": msg
            }));
        }
    };

    let volcano_code = payload.volcano_code.unwrap_or_else(|| "MAR".to_owned());
    let recommendation_text = payload.recommendation_text.unwrap_or_else(|| {
        "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek)."
            .to_owned()
    });

    let zone = OfficialZone::from_magma_recommendation(
        "zone-active-primary",
        volcano_code,
        mode,
        "MAGMA Indonesia, PVMBG",
        1_796_860_000,
        default_crater(),
        recommendation_text.clone(),
    );

    let snapshots = vec![PresenceSnapshot {
        trip_id: [0x10; 16],
        mode: OperationalMode::Live,
        position: LatLon {
            lat: -0.3840,
            lon: 100.4736,
        },
        sos: false,
        moving: true,
        off_trail: false,
    }];

    match headcount(&zone, &snapshots, mode) {
        Ok(hc) => Json(json!({
            "zone_id": hc.zone_id,
            "mode": hc.mode,
            "total_inside": hc.total_inside,
            "sos_count": hc.sos_count,
            "stationary_count": hc.stationary_count,
            "off_trail_count": hc.off_trail_count,
            "recommendation_text": recommendation_text
        })),
        Err(_) => Json(json!({
            "ok": false,
            "mode": mode,
            "error": "headcount evaluation failed"
        })),
    }
}

#[laravel::input]
#[derive(Debug)]
pub struct BundleIngestHttpRequest {
    pub root_public_key: Vec<u8>,
    pub region_cert_json: String,
    pub revocations_json: String,
    pub relay_cert_json: String,
    pub batch_seq: u64,
    pub raw_records: Vec<u8>,
    pub relay_signature: Vec<u8>,
    pub server_now_unix: u64,
}

#[laravel::input]
#[derive(Debug)]
pub struct EwsReassembleRequest {
    pub fragments: Vec<Vec<u8>>,
}

pub async fn ingest_bundle(Json(payload): Json<BundleIngestHttpRequest>) -> Json<serde_json::Value> {
    let Ok(root_pk) = <[u8; ED25519_KEY_LEN]>::try_from(payload.root_public_key.as_slice()) else {
        return Json(json!({
            "ok": false,
            "error": "root_public_key must be exactly 32 bytes"
        }));
    };

    let Ok(region_cert) = serde_json::from_str::<RegionKeyCert>(&payload.region_cert_json) else {
        return Json(json!({
            "ok": false,
            "error": "invalid region_cert_json"
        }));
    };

    let Ok(revocations) = serde_json::from_str::<RevocationList>(&payload.revocations_json) else {
        return Json(json!({
            "ok": false,
            "error": "invalid revocations_json"
        }));
    };

    let Ok(relay_cert) = serde_json::from_str::<DeviceCert>(&payload.relay_cert_json) else {
        return Json(json!({
            "ok": false,
            "error": "invalid relay_cert_json"
        }));
    };

    let Ok(receipt_signer) = Ed25519Signer::from_seed([0x5A; 32]) else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize receipt signer"
        }));
    };

    let mut ledger = PresenceLedger::new();
    let trip_index = TripIndex::new();
    let upload = BundleUpload {
        relay_cert: &relay_cert,
        batch_seq: payload.batch_seq,
        raw_records: &payload.raw_records,
        relay_signature: &payload.relay_signature,
    };

    match ledger.ingest_bundle(
        &upload,
        &root_pk,
        &region_cert,
        &revocations,
        &trip_index,
        &NoopTrailLocator,
        &receipt_signer,
        payload.server_now_unix,
    ) {
        Ok(res) => Json(json!({
            "ok": true,
            "newly_inserted": res.newly_inserted,
            "idempotent_replays": res.idempotent_replays,
            "accepted_count": res.accepted_ids.len(),
            "rejected": res.rejected,
            "receipt": res.receipt,
        })),
        Err(err) => Json(json!({
            "ok": false,
            "error": err.to_string(),
        })),
    }
}

pub async fn reassemble_ews(Json(payload): Json<EwsReassembleRequest>) -> Json<serde_json::Value> {
    match reassemble_ews_fragments(&payload.fragments) {
        Ok(ews_bytes) => Json(json!({
            "ok": true,
            "payload_len": ews_bytes.len(),
            "payload": ews_bytes.to_vec(),
        })),
        Err(err) => Json(json!({
            "ok": false,
            "error": err.to_string(),
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime")
    }

    #[test]
    fn check_booking_blocks_route_inside_danger_radius() {
        let rt = runtime();
        let req = BookingCheckRequest {
            mode: Some("LIVE".to_owned()),
            volcano_code: Some("MAR".to_owned()),
            recommendation_text: Some(
                "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas."
                    .to_owned(),
            ),
            waypoints: vec![
                WaypointInput {
                    lat: -0.4100,
                    lon: 100.4736,
                },
                WaypointInput {
                    lat: -0.3810,
                    lon: 100.4736,
                },
            ],
        };

        let Json(body) = rt.block_on(check_booking(Json(req)));
        assert_eq!(body["blocked_by_active_zone"], json!(true));
        assert!(body["intersecting_zone_count"].as_u64().unwrap_or(0) >= 1);
    }

    #[test]
    fn check_booking_allows_safe_route_outside_radius() {
        let rt = runtime();
        let req = BookingCheckRequest {
            mode: Some("LIVE".to_owned()),
            volcano_code: Some("MAR".to_owned()),
            recommendation_text: Some(
                "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas."
                    .to_owned(),
            ),
            waypoints: vec![
                WaypointInput {
                    lat: -0.5000,
                    lon: 100.4736,
                },
                WaypointInput {
                    lat: -0.5200,
                    lon: 100.4900,
                },
            ],
        };

        let Json(body) = rt.block_on(check_booking(Json(req)));
        assert_eq!(body["blocked_by_active_zone"], json!(false));
        assert_eq!(body["intersecting_zone_count"], json!(0));
    }

    #[test]
    fn handlers_isolate_live_and_simulasi_and_reject_invalid_input() {
        let rt = runtime();

        let live_booking = BookingCheckRequest {
            mode: Some("LIVE".to_owned()),
            volcano_code: None,
            recommendation_text: None,
            waypoints: vec![WaypointInput {
                lat: -0.5000,
                lon: 100.4736,
            }],
        };
        let Json(live_booking_res) = rt.block_on(check_booking(Json(live_booking)));
        assert_eq!(live_booking_res["mode"], json!(OperationalMode::Live));

        let sim_booking = BookingCheckRequest {
            mode: Some("SIMULASI".to_owned()),
            volcano_code: None,
            recommendation_text: None,
            waypoints: vec![WaypointInput {
                lat: -0.5000,
                lon: 100.4736,
            }],
        };
        let Json(sim_booking_res) = rt.block_on(check_booking(Json(sim_booking)));
        assert_eq!(sim_booking_res["mode"], json!(OperationalMode::Simulasi));

        let bad_mode_req = BookingCheckRequest {
            mode: Some("SIMLASI_TYPO".to_owned()),
            volcano_code: None,
            recommendation_text: None,
            waypoints: vec![],
        };
        let Json(bad_mode_res) = rt.block_on(check_booking(Json(bad_mode_req)));
        assert_eq!(bad_mode_res["ok"], json!(false));

        let bad_coord_req = BookingCheckRequest {
            mode: Some("LIVE".to_owned()),
            volcano_code: None,
            recommendation_text: None,
            waypoints: vec![WaypointInput {
                lat: 120.0,
                lon: 100.4736,
            }],
        };
        let Json(bad_coord_res) = rt.block_on(check_booking(Json(bad_coord_req)));
        assert_eq!(bad_coord_res["ok"], json!(false));

        let sim_hc_req = BookingCheckRequest {
            mode: Some("SIMULASI".to_owned()),
            volcano_code: None,
            recommendation_text: None,
            waypoints: vec![],
        };
        let Json(sim_hc_res) = rt.block_on(sample_headcount(Json(sim_hc_req)));
        assert_eq!(sim_hc_res["mode"], json!(OperationalMode::Simulasi));
    }

    #[test]
    fn ews_reassemble_handler_roundtrips_and_rejects_bad_fragments() {
        let rt = runtime();
        let original: Vec<u8> = (0u8..77).collect();
        let frags: Vec<Vec<u8>> = original.chunks(11).map(<[u8]>::to_vec).collect();

        let Json(ok_res) = rt.block_on(reassemble_ews(Json(EwsReassembleRequest {
            fragments: frags.clone(),
        })));
        assert_eq!(ok_res["ok"], json!(true));
        assert_eq!(ok_res["payload_len"], json!(77));

        let Json(err_res) = rt.block_on(reassemble_ews(Json(EwsReassembleRequest {
            fragments: frags[..6].to_vec(),
        })));
        assert_eq!(err_res["ok"], json!(false));
    }
}
