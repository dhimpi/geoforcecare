use std::sync::{Arc, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gfc_exposure::headcount::{PresenceSnapshot, headcount};
use gfc_exposure::route::check_route_exposure;
use gfc_exposure::zone::OfficialZone;
use gfc_exposure::{LatLon, OperationalMode};
use gfc_ledger::ingest::{BundleUpload, NoopTrailLocator, PresenceLedger, TripIndex};
use gfc_protocol::{derive_trip_keys, reassemble_ews_fragments};
use gfc_trust::alert::{AlertMode, SignedAlert, UnsignedAlert};
use gfc_trust::cert::{DeviceCert, ED25519_KEY_LEN, Ed25519Signer, RegionKeyCert};
use gfc_trust::revocation::RevocationList;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;

const MAX_WAYPOINTS: usize = 1000;

pub struct LedgerRuntime {
    pub ledger: PresenceLedger,
    pub trip_index: TripIndex,
    pub receipt_signer: Ed25519Signer,
    pub persisted_records: u64,
    pub active_alerts: Vec<SignedAlert>,
}

impl LedgerRuntime {
    fn new_with_seed(seed: [u8; 32]) -> Result<Self, gfc_trust::TrustError> {
        Ok(Self {
            ledger: PresenceLedger::new(),
            trip_index: TripIndex::new(),
            receipt_signer: Ed25519Signer::from_seed(seed)?,
            persisted_records: 0,
            active_alerts: Vec::new(),
        })
    }
}

#[derive(Clone)]
pub struct SharedLedger {
    inner: Arc<RwLock<LedgerRuntime>>,
}

impl SharedLedger {
    pub fn with_seed(seed: [u8; 32]) -> Result<Self, gfc_trust::TrustError> {
        Ok(Self {
            inner: Arc::new(RwLock::new(LedgerRuntime::new_with_seed(seed)?)),
        })
    }

    pub fn persisted_record_count(&self) -> u64 {
        self.inner.read().map(|guard| guard.persisted_records).unwrap_or(0)
    }

    pub fn active_alert_count(&self) -> usize {
        self.inner.read().map(|guard| guard.active_alerts.len()).unwrap_or(0)
    }
}

static GLOBAL_LEDGER: OnceLock<SharedLedger> = OnceLock::new();

pub fn shared_ledger() -> Option<&'static SharedLedger> {
    if let Some(existing) = GLOBAL_LEDGER.get() {
        return Some(existing);
    }
    let created = SharedLedger::with_seed([0x5A; 32]).ok()?;
    let _ = GLOBAL_LEDGER.set(created);
    GLOBAL_LEDGER.get()
}

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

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

fn resolve_alert_mode(raw: Option<&str>) -> Result<AlertMode, &'static str> {
    match raw.map(str::trim).map(str::to_ascii_uppercase).as_deref() {
        None | Some("") | Some("LIVE") => Ok(AlertMode::Live),
        Some("SIMULASI") | Some("SIMULATION") => Ok(AlertMode::Simulasi),
        Some(_) => Err("invalid alert mode; expected LIVE or SIMULASI"),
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
    let persisted_records = shared_ledger().map(SharedLedger::persisted_record_count).unwrap_or(0);
    let active_alerts = shared_ledger().map(SharedLedger::active_alert_count).unwrap_or(0);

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
        "mode_isolation": ["LIVE", "SIMULASI"],
        "persisted_ledger_records": persisted_records,
        "active_signed_alerts": active_alerts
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
        "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek).".to_owned()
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
        "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek).".to_owned()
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
pub struct TripRegisterHttpRequest {
    pub trip_id: Vec<u8>,
    pub device_key: Vec<u8>,
    pub epoch_start: u64,
    pub epoch_end: u64,
}

pub fn register_trip_with_state(state: &SharedLedger, payload: TripRegisterHttpRequest) -> Json<serde_json::Value> {
    let Ok(trip_id) = <[u8; 16]>::try_from(payload.trip_id.as_slice()) else {
        return Json(json!({
            "ok": false,
            "error": "trip_id must be exactly 16 bytes"
        }));
    };
    let Ok(k_dev) = <[u8; 16]>::try_from(payload.device_key.as_slice()) else {
        return Json(json!({
            "ok": false,
            "error": "device_key must be exactly 16 bytes"
        }));
    };

    if payload.epoch_end < payload.epoch_start {
        return Json(json!({
            "ok": false,
            "error": "epoch_end must be >= epoch_start"
        }));
    }

    let trip_keys = derive_trip_keys(&k_dev, &trip_id);
    let Ok(mut guard) = state.inner.write() else {
        return Json(json!({
            "ok": false,
            "error": "ledger state lock poisoned"
        }));
    };

    guard
        .trip_index
        .register_trip_epochs(trip_id, &trip_keys, payload.epoch_start, payload.epoch_end);

    Json(json!({
        "ok": true,
        "epoch_start": payload.epoch_start,
        "epoch_end": payload.epoch_end
    }))
}

pub async fn register_trip(Json(payload): Json<TripRegisterHttpRequest>) -> Json<serde_json::Value> {
    let Some(state) = shared_ledger() else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize shared ledger state"
        }));
    };
    register_trip_with_state(state, payload)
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

pub fn ingest_bundle_with_state(state: &SharedLedger, payload: BundleIngestHttpRequest) -> Json<serde_json::Value> {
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

    let Ok(mut guard) = state.inner.write() else {
        return Json(json!({
            "ok": false,
            "error": "ledger state lock poisoned"
        }));
    };

    let LedgerRuntime {
        ledger,
        trip_index,
        receipt_signer,
        persisted_records,
        ..
    } = &mut *guard;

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
        trip_index,
        &NoopTrailLocator,
        receipt_signer,
        payload.server_now_unix,
    ) {
        Ok(res) => {
            *persisted_records = persisted_records.saturating_add(res.newly_inserted as u64);
            Json(json!({
                "ok": true,
                "newly_inserted": res.newly_inserted,
                "idempotent_replays": res.idempotent_replays,
                "accepted_count": res.accepted_ids.len(),
                "rejected": res.rejected,
                "receipt": res.receipt,
                "total_persisted_records": *persisted_records,
            }))
        }
        Err(err) => Json(json!({
            "ok": false,
            "error": err.to_string(),
        })),
    }
}

pub async fn ingest_bundle(Json(payload): Json<BundleIngestHttpRequest>) -> Json<serde_json::Value> {
    let Some(state) = shared_ledger() else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize shared ledger state"
        }));
    };
    ingest_bundle_with_state(state, payload)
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

#[laravel::input]
#[derive(Debug)]
pub struct AlertIssueHttpRequest {
    pub alert_id: String,
    pub mode: Option<String>,
    pub source: Option<String>,
    pub volcano_code: String,
    pub level_text: String,
    pub recommendation_text: String,
    pub magma_published_at: u64,
    pub gfc_fetched_at: u64,
    pub gfc_signed_at: u64,
    pub ttl_secs: u64,
    pub zone_ref: String,
}

#[laravel::input]
#[derive(Debug)]
pub struct AlertVerifyHttpRequest {
    pub signed_alert_json: String,
    pub signing_public_key: Option<Vec<u8>>,
    pub expected_mode: Option<String>,
    pub now_unix: u64,
}

#[laravel::query]
#[derive(Debug, Default)]
pub struct ActiveAlertsQuery {
    pub mode: Option<String>,
    pub volcano_code: Option<String>,
    pub now_unix: Option<u64>,
}

pub fn issue_alert_with_state(state: &SharedLedger, payload: AlertIssueHttpRequest) -> Json<serde_json::Value> {
    let mode = match resolve_alert_mode(payload.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "error": msg
            }));
        }
    };

    let draft = UnsignedAlert {
        alert_id: payload.alert_id,
        mode,
        source: payload.source.unwrap_or_else(|| "MAGMA Indonesia, PVMBG".to_owned()),
        volcano_code: payload.volcano_code,
        level_text: payload.level_text,
        recommendation_text: payload.recommendation_text,
        magma_published_at: payload.magma_published_at,
        gfc_fetched_at: payload.gfc_fetched_at,
        gfc_signed_at: payload.gfc_signed_at,
        ttl_secs: payload.ttl_secs,
        zone_ref: payload.zone_ref,
    };

    let Ok(mut guard) = state.inner.write() else {
        return Json(json!({
            "ok": false,
            "error": "ledger state lock poisoned"
        }));
    };

    let signed = match SignedAlert::sign(&guard.receipt_signer, draft) {
        Ok(a) => a,
        Err(err) => {
            return Json(json!({
                "ok": false,
                "error": err.to_string()
            }));
        }
    };

    let signer_public_key = guard.receipt_signer.public_key().to_vec();
    let Ok(signed_alert_json) = serde_json::to_string(&signed) else {
        return Json(json!({
            "ok": false,
            "error": "failed to serialize SignedAlert"
        }));
    };

    guard
        .active_alerts
        .retain(|existing| existing.alert_id != signed.alert_id);
    guard.active_alerts.push(signed.clone());
    let active_alert_count = guard.active_alerts.len();

    Json(json!({
        "ok": true,
        "signed_alert": signed,
        "signed_alert_json": signed_alert_json,
        "signer_public_key": signer_public_key,
        "active_alert_count": active_alert_count
    }))
}

pub async fn issue_alert(Json(payload): Json<AlertIssueHttpRequest>) -> Json<serde_json::Value> {
    let Some(state) = shared_ledger() else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize shared ledger state"
        }));
    };
    issue_alert_with_state(state, payload)
}

pub fn verify_alert_with_state(state: &SharedLedger, payload: AlertVerifyHttpRequest) -> Json<serde_json::Value> {
    let expected_mode = match resolve_alert_mode(payload.expected_mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "error": msg
            }));
        }
    };

    let Ok(alert) = serde_json::from_str::<SignedAlert>(&payload.signed_alert_json) else {
        return Json(json!({
            "ok": false,
            "error": "invalid signed_alert_json"
        }));
    };

    let pubkey: [u8; ED25519_KEY_LEN] = match payload.signing_public_key {
        Some(bytes) => {
            let Ok(arr) = <[u8; ED25519_KEY_LEN]>::try_from(bytes.as_slice()) else {
                return Json(json!({
                    "ok": false,
                    "error": "signing_public_key must be exactly 32 bytes"
                }));
            };
            arr
        }
        None => {
            let Ok(guard) = state.inner.read() else {
                return Json(json!({
                    "ok": false,
                    "error": "ledger state lock poisoned"
                }));
            };
            guard.receipt_signer.public_key()
        }
    };

    match alert.verify(&pubkey, expected_mode, payload.now_unix) {
        Ok(()) => Json(json!({
            "ok": true,
            "verified": true,
            "alert_id": alert.alert_id,
            "mode": alert.mode,
            "volcano_code": alert.volcano_code,
            "level_text": alert.level_text,
            "recommendation_text": alert.recommendation_text,
            "zone_ref": alert.zone_ref,
            "expires_at": alert.gfc_signed_at.saturating_add(alert.ttl_secs)
        })),
        Err(err) => Json(json!({
            "ok": false,
            "verified": false,
            "error": err.to_string()
        })),
    }
}

pub async fn verify_alert(Json(payload): Json<AlertVerifyHttpRequest>) -> Json<serde_json::Value> {
    let Some(state) = shared_ledger() else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize shared ledger state"
        }));
    };
    verify_alert_with_state(state, payload)
}

pub fn active_alerts_with_state(state: &SharedLedger, query: ActiveAlertsQuery) -> Json<serde_json::Value> {
    let expected_mode = match resolve_alert_mode(query.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => {
            return Json(json!({
                "ok": false,
                "error": msg
            }));
        }
    };

    let now_unix = query.now_unix.unwrap_or_else(current_unix_secs);
    let volcano_filter = query
        .volcano_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase);

    let Ok(guard) = state.inner.read() else {
        return Json(json!({
            "ok": false,
            "error": "ledger state lock poisoned"
        }));
    };

    let signer_public_key = guard.receipt_signer.public_key().to_vec();
    let items: Vec<serde_json::Value> = guard
        .active_alerts
        .iter()
        .filter(|alert| {
            let expires_at = alert.gfc_signed_at.saturating_add(alert.ttl_secs);
            let mode_matches = alert.mode == expected_mode;
            let not_expired = now_unix <= expires_at;
            let volcano_matches = volcano_filter
                .as_deref()
                .map(|code| alert.volcano_code.eq_ignore_ascii_case(code))
                .unwrap_or(true);
            mode_matches && not_expired && volcano_matches
        })
        .filter_map(|alert| {
            let signed_alert_json = serde_json::to_string(alert).ok()?;
            Some(json!({
                "alert_id": alert.alert_id,
                "mode": alert.mode,
                "source": alert.source,
                "volcano_code": alert.volcano_code,
                "level_text": alert.level_text,
                "recommendation_text": alert.recommendation_text,
                "zone_ref": alert.zone_ref,
                "expires_at": alert.gfc_signed_at.saturating_add(alert.ttl_secs),
                "signed_alert": alert,
                "signed_alert_json": signed_alert_json,
            }))
        })
        .collect();

    Json(json!({
        "ok": true,
        "mode": expected_mode,
        "now_unix": now_unix,
        "signer_public_key": signer_public_key,
        "count": items.len(),
        "alerts": items,
    }))
}

pub async fn active_alerts(Query(query): Query<ActiveAlertsQuery>) -> Json<serde_json::Value> {
    let Some(state) = shared_ledger() else {
        return Json(json!({
            "ok": false,
            "error": "failed to initialize shared ledger state"
        }));
    };
    active_alerts_with_state(state, query)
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
                "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas.".to_owned(),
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
                "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas.".to_owned(),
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

    #[test]
    fn shared_ledger_persists_trip_and_deduplicates_across_requests() {
        use gfc_ledger::ingest::compute_bundle_digest;
        use gfc_protocol::{BeaconFields, ObservationRecord, derive_device_key, encode, epoch_of, minute_of};
        use gfc_trust::cert::P256TestSigner;
        use std::collections::BTreeSet;

        let state = SharedLedger::with_seed([0x5A; 32]).unwrap();
        let root = Ed25519Signer::from_seed([0x11; 32]).unwrap();
        let region = Ed25519Signer::from_seed([0x22; 32]).unwrap();
        let region_cert = RegionKeyCert::issue(&root, "tn-semeru", region.public_key(), 1_000, 9_000_000_000).unwrap();

        let relay_p256 = P256TestSigner::generate().unwrap();
        let relay_cert = DeviceCert::issue(
            &region,
            [0xD1; 16],
            "tn-semeru",
            relay_p256.public_key_bytes(),
            1_000,
            9_000_000_000,
        )
        .unwrap();
        let revocations = RevocationList::issue(&root, 1, 1_500, BTreeSet::new(), BTreeSet::new()).unwrap();

        let dev_id = [0xBB; 16];
        let trip_id = [0xCC; 16];
        let k_dev = derive_device_key(&[0x77; 32], &dev_id);
        let trip_keys = derive_trip_keys(&k_dev, &trip_id);

        let t0 = 1_796_860_810u64;
        let epoch = epoch_of(t0);
        let minute = minute_of(t0);

        let Json(reg_res) = register_trip_with_state(
            &state,
            TripRegisterHttpRequest {
                trip_id: trip_id.to_vec(),
                device_key: k_dev.to_vec(),
                epoch_start: epoch,
                epoch_end: epoch + 10,
            },
        );
        assert_eq!(reg_res["ok"], json!(true));

        let fields = BeaconFields::new(12, 30, 6, minute).unwrap().with_moving(true);
        let beacon = encode(&trip_keys, epoch, &fields);
        let rec = ObservationRecord {
            beacon,
            rx_time: u32::try_from(t0 + 2).unwrap(),
            rx_lat_e7: -81_077_000,
            rx_lon_e7: 1_129_220_000,
            rssi: -70,
            flags: 0,
        };
        let raw_records = rec.to_bytes().to_vec();
        let digest1 = compute_bundle_digest(&relay_cert.device_id, 1, &raw_records);
        let sig1 = relay_p256.sign(&digest1).unwrap();

        let Json(first_res) = ingest_bundle_with_state(
            &state,
            BundleIngestHttpRequest {
                root_public_key: root.public_key().to_vec(),
                region_cert_json: serde_json::to_string(&region_cert).unwrap(),
                revocations_json: serde_json::to_string(&revocations).unwrap(),
                relay_cert_json: serde_json::to_string(&relay_cert).unwrap(),
                batch_seq: 1,
                raw_records: raw_records.clone(),
                relay_signature: sig1,
                server_now_unix: t0 + 10,
            },
        );
        assert_eq!(first_res["ok"], json!(true));
        assert_eq!(first_res["newly_inserted"], json!(1));
        assert_eq!(first_res["total_persisted_records"], json!(1));
        assert!(first_res["receipt"].is_object());

        let digest2 = compute_bundle_digest(&relay_cert.device_id, 2, &raw_records);
        let sig2 = relay_p256.sign(&digest2).unwrap();

        let Json(replay_res) = ingest_bundle_with_state(
            &state,
            BundleIngestHttpRequest {
                root_public_key: root.public_key().to_vec(),
                region_cert_json: serde_json::to_string(&region_cert).unwrap(),
                revocations_json: serde_json::to_string(&revocations).unwrap(),
                relay_cert_json: serde_json::to_string(&relay_cert).unwrap(),
                batch_seq: 2,
                raw_records,
                relay_signature: sig2,
                server_now_unix: t0 + 15,
            },
        );
        assert_eq!(replay_res["ok"], json!(true));
        assert_eq!(replay_res["newly_inserted"], json!(0));
        assert_eq!(replay_res["total_persisted_records"], json!(1));
    }

    #[test]
    fn signed_alert_issue_and_verify_enforces_verbatim_and_mode_isolation() {
        let state = SharedLedger::with_seed([0x5A; 32]).unwrap();
        let rec_text =
            "Masyarakat di sekitar Gunung Marapi tidak diperbolehkan memasuki radius 3 km dari Kawah Verbeek.";

        let Json(issued) = issue_alert_with_state(
            &state,
            AlertIssueHttpRequest {
                alert_id: "alert-marapi-krb-01".to_owned(),
                mode: Some("LIVE".to_owned()),
                source: None,
                volcano_code: "MAR".to_owned(),
                level_text: "Level III (Siaga)".to_owned(),
                recommendation_text: rec_text.to_owned(),
                magma_published_at: 1_796_860_000,
                gfc_fetched_at: 1_796_860_005,
                gfc_signed_at: 1_796_860_010,
                ttl_secs: 600,
                zone_ref: "marapi-krb-3km".to_owned(),
            },
        );
        assert_eq!(issued["ok"], json!(true));
        assert_eq!(issued["active_alert_count"], json!(1));
        let alert_json = issued["signed_alert_json"].as_str().unwrap().to_owned();

        let Json(verified_ok) = verify_alert_with_state(
            &state,
            AlertVerifyHttpRequest {
                signed_alert_json: alert_json.clone(),
                signing_public_key: None,
                expected_mode: Some("LIVE".to_owned()),
                now_unix: 1_796_860_300,
            },
        );
        assert_eq!(verified_ok["ok"], json!(true));
        assert_eq!(verified_ok["verified"], json!(true));
        assert_eq!(verified_ok["recommendation_text"], json!(rec_text));

        let Json(mode_mismatch) = verify_alert_with_state(
            &state,
            AlertVerifyHttpRequest {
                signed_alert_json: alert_json.clone(),
                signing_public_key: None,
                expected_mode: Some("SIMULASI".to_owned()),
                now_unix: 1_796_860_300,
            },
        );
        assert_eq!(mode_mismatch["ok"], json!(false));
        assert_eq!(mode_mismatch["verified"], json!(false));

        let tampered_json = alert_json.replace("Kawah Verbeek.", "Kawah Verbeek!");
        let Json(tampered_res) = verify_alert_with_state(
            &state,
            AlertVerifyHttpRequest {
                signed_alert_json: tampered_json,
                signing_public_key: None,
                expected_mode: Some("LIVE".to_owned()),
                now_unix: 1_796_860_300,
            },
        );
        assert_eq!(tampered_res["ok"], json!(false));
        assert_eq!(tampered_res["verified"], json!(false));
    }

    #[test]
    fn active_alerts_feed_filters_by_mode_volcano_and_ttl() {
        let state = SharedLedger::with_seed([0x5A; 32]).unwrap();

        // Terbitkan 1 peringatan LIVE (MAR, berlaku hingga 1_796_860_610)
        let _ = issue_alert_with_state(
            &state,
            AlertIssueHttpRequest {
                alert_id: "alert-live-mar-01".to_owned(),
                mode: Some("LIVE".to_owned()),
                source: None,
                volcano_code: "MAR".to_owned(),
                level_text: "Level III (Siaga)".to_owned(),
                recommendation_text: "Radius bahaya 3 km dari Kawah Verbeek.".to_owned(),
                magma_published_at: 1_796_860_000,
                gfc_fetched_at: 1_796_860_005,
                gfc_signed_at: 1_796_860_010,
                ttl_secs: 600,
                zone_ref: "marapi-krb-3km".to_owned(),
            },
        );

        // Terbitkan 1 peringatan SIMULASI (SMR, berlaku hingga 1_796_861_210)
        let _ = issue_alert_with_state(
            &state,
            AlertIssueHttpRequest {
                alert_id: "alert-sim-smr-01".to_owned(),
                mode: Some("SIMULASI".to_owned()),
                source: None,
                volcano_code: "SMR".to_owned(),
                level_text: "Level IV (Awas) [SIMULASI]".to_owned(),
                recommendation_text: "Simulasi evakuasi warga KRB sektor tenggara 5 km.".to_owned(),
                magma_published_at: 1_796_860_000,
                gfc_fetched_at: 1_796_860_005,
                gfc_signed_at: 1_796_860_010,
                ttl_secs: 1200,
                zone_ref: "semeru-krb-5km".to_owned(),
            },
        );

        // 1. Feed LIVE hanya memuat alert-live-mar-01 sebelum TTL berakhir
        let Json(live_feed) = active_alerts_with_state(
            &state,
            ActiveAlertsQuery {
                mode: Some("LIVE".to_owned()),
                volcano_code: None,
                now_unix: Some(1_796_860_500),
            },
        );
        assert_eq!(live_feed["ok"], json!(true));
        assert_eq!(live_feed["count"], json!(1));
        assert_eq!(live_feed["alerts"][0]["alert_id"], json!("alert-live-mar-01"));

        // 2. Setelah TTL LIVE berakhir pada 1_796_860_700 -> feed LIVE kosong, feed SIMULASI masih aktif
        let Json(live_expired) = active_alerts_with_state(
            &state,
            ActiveAlertsQuery {
                mode: Some("LIVE".to_owned()),
                volcano_code: None,
                now_unix: Some(1_796_860_700),
            },
        );
        assert_eq!(live_expired["count"], json!(0));

        let Json(sim_feed) = active_alerts_with_state(
            &state,
            ActiveAlertsQuery {
                mode: Some("SIMULASI".to_owned()),
                volcano_code: Some("smr".to_owned()),
                now_unix: Some(1_796_860_700),
            },
        );
        assert_eq!(sim_feed["count"], json!(1));
        assert_eq!(sim_feed["alerts"][0]["alert_id"], json!("alert-sim-smr-01"));
    }
}
