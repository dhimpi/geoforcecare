//! GFC HTTP handlers.
//!
//! Every trust decision uses server-held anchors (`TrustAnchors`), never values
//! supplied by the client. Persistent state lives in PostgreSQL via
//! `crate::repositories`; the in-memory `PresenceLedger` is rebuilt per request
//! for verification and the database provides idempotency through unique
//! constraints.

use std::collections::{BTreeSet, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use gfc_exposure::headcount::headcount;
use gfc_exposure::route::check_route_exposure;
use gfc_exposure::zone::OfficialZone;
use gfc_exposure::{LatLon, OperationalMode};
use gfc_ledger::ingest::{BundleUpload, NoopTrailLocator, PresenceLedger, TripIndex};
use gfc_magma::overview::overview;
use gfc_magma::{DataMode, MagmaHub, SIMULATION_SOURCE};
use gfc_protocol::{derive_trip_keys, epoch_of, reassemble_ews_fragments, split_ews_payload};
use gfc_rpc::pb::{BatteryPoint, BatteryRequest};
use gfc_trust::alert::{AlertMode, SignedAlert, UnsignedAlert};
use gfc_trust::cert::{DeviceCert, ED25519_KEY_LEN};
use gfc_trust::revocation::RevocationList;
use gfc_trust::transparency::{GENESIS_PREV_HASH, SignedTreeHead, TransparencyEvent, verify_chain};
use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::config::ml::MlGateway;
use crate::config::services::{DEVICE_CERT_TTL_SECS, TrustAnchors};
use crate::ml_battery::{
    DEFAULT_HORIZON_MINUTES, MAX_HORIZON_MINUTES, STEP_MINUTES, forecast_battery_or_fallback, ml_health_status,
    observation_to_battery_point, resolve_duty_mode_code,
};
use crate::repositories::{alerts, audits, devices, mode_str, observations, transparency, trips, zones};

const MAX_WAYPOINTS: usize = 1000;
const MAX_SYNC_SKEW_SECS: u64 = 300;

type ApiResponse = (StatusCode, Json<serde_json::Value>);

fn ok_json(value: serde_json::Value) -> ApiResponse {
    (StatusCode::OK, Json(value))
}

fn err_json(status: StatusCode, message: impl Into<String>) -> ApiResponse {
    (status, Json(json!({ "ok": false, "error": message.into() })))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn db_mode(raw: &str) -> OperationalMode {
    if raw.trim().eq_ignore_ascii_case("LIVE") {
        OperationalMode::Live
    } else {
        OperationalMode::Simulasi
    }
}

fn empty_revocation() -> RevocationList {
    RevocationList {
        seq_no: 0,
        published_at: 0,
        revoked_device_ids: BTreeSet::new(),
        revoked_trip_ids: BTreeSet::new(),
        signature: Vec::new(),
    }
}

fn decode_hex(raw: &str) -> Option<Vec<u8>> {
    let raw = raw.trim();
    if !raw.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len() / 2);
    let (pairs, _) = raw.as_bytes().as_chunks::<2>();
    for pair in pairs {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit(u32::from(byte >> 4), 16).unwrap_or('0'));
        out.push(char::from_digit(u32::from(byte & 0x0f), 16).unwrap_or('0'));
    }
    out
}

fn admin_authorized(request: &Request, expected: Option<&str>) -> Result<(), ApiResponse> {
    let Some(expected) = expected.filter(|token| !token.trim().is_empty()) else {
        return Err(err_json(
            StatusCode::SERVICE_UNAVAILABLE,
            "admin token is not configured on the server",
        ));
    };
    let Some(header) = request.header("authorization") else {
        return Err(err_json(StatusCode::UNAUTHORIZED, "missing Authorization header"));
    };
    let Some(token) = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
    else {
        return Err(err_json(
            StatusCode::UNAUTHORIZED,
            "Authorization header must use the Bearer scheme",
        ));
    };
    if bool::from(token.trim().as_bytes().ct_eq(expected.trim().as_bytes())) {
        Ok(())
    } else {
        Err(err_json(StatusCode::FORBIDDEN, "invalid admin token"))
    }
}

fn resolve_mode(raw: Option<&str>) -> Result<OperationalMode, &'static str> {
    match raw.map(str::trim).map(str::to_ascii_uppercase).as_deref() {
        None | Some("") | Some("SIMULASI") | Some("SIMULATION") => Ok(OperationalMode::Simulasi),
        Some("LIVE") => Ok(OperationalMode::Live),
        Some(_) => Err("invalid operational mode; expected LIVE or SIMULASI"),
    }
}

fn resolve_alert_mode(raw: Option<&str>) -> Result<AlertMode, &'static str> {
    match raw.map(str::trim).map(str::to_ascii_uppercase).as_deref() {
        None | Some("") | Some("SIMULASI") | Some("SIMULATION") => Ok(AlertMode::Simulasi),
        Some("LIVE") => Ok(AlertMode::Live),
        Some(_) => Err("invalid alert mode; expected LIVE or SIMULASI"),
    }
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

/// Demo crater centre for SIMULASI only (Marapi summit). LIVE never uses it: the
/// centre comes from MAGMA's own volcano data for the requested code.
fn simulation_demo_crater() -> LatLon {
    LatLon::new(-0.3808, 100.4736).unwrap_or(LatLon {
        lat: -0.3808,
        lon: 100.4736,
    })
}

/// Sample recommendation for SIMULASI when the client sends none. Labelled with
/// [`SIMULATION_SOURCE`], never with MAGMA's name.
const SIMULATION_SAMPLE_RECOMMENDATION: &str =
    "Masyarakat tidak diperbolehkan memasuki wilayah radius 3 km dari pusat aktivitas (Kawah Verbeek).";

/// The zone a booking check or headcount evaluates, with what the response must
/// show about where it came from.
struct ZoneInputs {
    zone: OfficialZone,
    attribution: serde_json::Value,
}

/// Builds the zone for `mode`.
///
/// LIVE: level, recommendation and summit come from the MAGMA poller byte for
/// byte; a client-supplied text is refused, an unknown code is `404`, and no data
/// yet is `503` (CLAUDE.md §2.2, §10.2). SIMULASI: the client's text or the
/// sample, on the demo crater, labelled as simulation.
fn zone_inputs(
    hub: &MagmaHub,
    mode: OperationalMode,
    volcano_code: Option<&str>,
    recommendation_text: Option<String>,
) -> Result<ZoneInputs, ApiResponse> {
    match mode {
        OperationalMode::Live => {
            if recommendation_text.is_some() {
                return Err(err_json(
                    StatusCode::BAD_REQUEST,
                    "recommendation_text hanya diterima pada mode SIMULASI; mode LIVE memakai rekomendasi MAGMA apa adanya",
                ));
            }
            let live = live_volcano(hub, volcano_code)?;
            let zone = OfficialZone::from_magma_recommendation(
                "zone-live-magma",
                live.code.clone(),
                OperationalMode::Live,
                live.source,
                // MAGMA's publication date stays a verbatim string in the
                // response; it is not reparsed into a timestamp here.
                0,
                live.crater,
                live.recommendation_text.clone(),
            );
            Ok(ZoneInputs {
                zone,
                attribution: live.attribution(),
            })
        }
        OperationalMode::Simulasi => {
            let code = volcano_code
                .map(str::trim)
                .filter(|code| !code.is_empty())
                .unwrap_or("MAR")
                .to_owned();
            let text = recommendation_text.unwrap_or_else(|| SIMULATION_SAMPLE_RECOMMENDATION.to_owned());
            let zone = OfficialZone::from_magma_recommendation(
                "zone-simulasi-demo",
                code.clone(),
                OperationalMode::Simulasi,
                SIMULATION_SOURCE,
                0,
                simulation_demo_crater(),
                text,
            );
            Ok(ZoneInputs {
                zone,
                attribution: json!({
                    "volcano_code": code,
                    "source": SIMULATION_SOURCE,
                    "watermark": "SIMULASI",
                    "synthetic_zone": true,
                }),
            })
        }
    }
}

/// One volcano's official data, verbatim, from the MAGMA poller.
struct LiveVolcano {
    code: String,
    name: String,
    level_text: String,
    level_date: Option<String>,
    recommendation_text: String,
    recommendation_kind: &'static str,
    recommendation_published: Option<String>,
    recommendation_notice_number: Option<String>,
    crater: LatLon,
    source: &'static str,
    disclaimer: &'static str,
    fetched_at: u64,
    stale: bool,
    stale_label: Option<&'static str>,
}

impl LiveVolcano {
    fn attribution(&self) -> serde_json::Value {
        json!({
            "volcano_code": self.code,
            "volcano_name": self.name,
            "level_text": self.level_text,
            "level_date": self.level_date,
            "recommendation_kind": self.recommendation_kind,
            "recommendation_published": self.recommendation_published,
            "recommendation_notice_number": self.recommendation_notice_number,
            "source": self.source,
            "disclaimer": self.disclaimer,
            "fetched_at": self.fetched_at,
            "stale": self.stale,
            "stale_label": self.stale_label,
        })
    }
}

fn live_volcano(hub: &MagmaHub, volcano_code: Option<&str>) -> Result<LiveVolcano, ApiResponse> {
    if hub.mode() != DataMode::Live {
        return Err(err_json(
            StatusCode::SERVICE_UNAVAILABLE,
            "data LIVE MAGMA tidak tersedia: poller berjalan dalam mode SIMULASI",
        ));
    }
    let Some(code) = volcano_code.map(str::trim).filter(|code| !code.is_empty()) else {
        return Err(err_json(StatusCode::BAD_REQUEST, "volcano_code wajib untuk mode LIVE"));
    };
    let (Some(status), Some(var)) = (hub.status_date(), hub.var()) else {
        return Err(err_json(StatusCode::SERVICE_UNAVAILABLE, "data MAGMA belum tersedia"));
    };
    let list = hub.volcano_list();
    let found = overview(
        &status.data,
        list.as_ref().map(|l| l.data.as_slice()),
        Some(var.data.as_slice()),
    )
    .into_iter()
    .find(|v| v.code.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(code)));
    let Some(found) = found else {
        return Err(err_json(
            StatusCode::NOT_FOUND,
            "volcano_code tidak dikenal di data MAGMA",
        ));
    };
    let Some(recommendation) = found.recommendation else {
        return Err(err_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            "MAGMA belum menerbitkan rekomendasi untuk gunung ini",
        ));
    };
    let crater = match (found.latitude, found.longitude) {
        (Some(lat), Some(lon)) => LatLon::new(lat, lon).ok(),
        _ => None,
    };
    let Some(crater) = crater else {
        return Err(err_json(
            StatusCode::UNPROCESSABLE_ENTITY,
            "data MAGMA tidak memuat koordinat puncak yang valid untuk gunung ini",
        ));
    };
    let stale = status.stale || var.stale;
    Ok(LiveVolcano {
        code: found.code.unwrap_or_else(|| code.to_owned()),
        name: found.name,
        level_text: found.level_text,
        level_date: found.level_date,
        recommendation_text: recommendation.text,
        recommendation_kind: recommendation.kind,
        recommendation_published: recommendation.published,
        recommendation_notice_number: recommendation.notice_number,
        crater,
        source: status.source,
        disclaimer: status.disclaimer,
        fetched_at: status.fetched_at_unix.min(var.fetched_at_unix),
        stale,
        stale_label: status.stale_label.or(var.stale_label),
    })
}

pub async fn status() -> Json<serde_json::Value> {
    let persisted = match db::query!("SELECT COUNT(*) FROM presence_observations")
        .scalar::<i64>()
        .await
    {
        Ok(value) => value.unwrap_or(0),
        Err(_) => -1,
    };
    let now_i64 = i64::try_from(now_secs()).unwrap_or(i64::MAX);
    let active_alerts =
        match db::query!("SELECT COUNT(*) FROM signed_alerts WHERE (gfc_signed_at + ttl_secs) >= {now_i64}")
            .scalar::<i64>()
            .await
        {
            Ok(value) => value.unwrap_or(0),
            Err(_) => -1,
        };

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
        "persisted_ledger_records": persisted,
        "active_signed_alerts": active_alerts
    }))
}

pub async fn check_booking(hub: Inject<MagmaHub>, Json(payload): Json<BookingCheckRequest>) -> ApiResponse {
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => return err_json(StatusCode::BAD_REQUEST, msg),
    };
    let points = match parse_waypoints(&payload.waypoints) {
        Ok(pts) => pts,
        Err(msg) => return err_json(StatusCode::BAD_REQUEST, msg),
    };
    let inputs = match zone_inputs(&hub, mode, payload.volcano_code.as_deref(), payload.recommendation_text) {
        Ok(inputs) => inputs,
        Err(response) => return response,
    };
    let recommendation_text = inputs.zone.recommendation_text.clone();
    let needs_manual_verification = inputs.zone.needs_manual_verification();

    match check_route_exposure(&points, &[inputs.zone], mode) {
        Ok(report) => {
            let mut body = json!(BookingCheckResponse {
                mode: report.mode,
                blocked_by_active_zone: report.blocked_by_active_zone,
                intersecting_zone_count: report.intersecting_zones.len(),
                manual_review_count: report.manual_review_zones.len(),
                recommendation_text,
                needs_manual_verification,
            });
            body["ok"] = json!(true);
            body["attribution"] = inputs.attribution;
            ok_json(body)
        }
        Err(_) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "route exposure evaluation failed"),
    }
}

pub async fn sample_headcount(hub: Inject<MagmaHub>, Json(payload): Json<BookingCheckRequest>) -> ApiResponse {
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(m) => m,
        Err(msg) => return err_json(StatusCode::BAD_REQUEST, msg),
    };
    let inputs = match zone_inputs(&hub, mode, payload.volcano_code.as_deref(), payload.recommendation_text) {
        Ok(inputs) => inputs,
        Err(response) => return response,
    };

    // Positions come from the ledger projection of the requested mode only; there
    // are no synthetic hikers here.
    let snapshots = match observations::current_snapshots(mode).await {
        Ok(snapshots) => snapshots,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    match headcount(&inputs.zone, &snapshots, mode) {
        Ok(hc) => ok_json(json!({
            "ok": true,
            "zone_id": hc.zone_id,
            "mode": hc.mode,
            "total_inside": hc.total_inside,
            "sos_count": hc.sos_count,
            "stationary_count": hc.stationary_count,
            "off_trail_count": hc.off_trail_count,
            "recommendation_text": inputs.zone.recommendation_text,
            "needs_manual_verification": inputs.zone.needs_manual_verification(),
            "attribution": inputs.attribution,
        })),
        Err(_) => err_json(StatusCode::INTERNAL_SERVER_ERROR, "headcount evaluation failed"),
    }
}

#[laravel::input]
#[derive(Debug)]
pub struct TripRegisterHttpRequest {
    pub trip_id: Vec<u8>,
    pub device_key: Vec<u8>,
    pub epoch_start: u64,
    pub epoch_end: u64,
    pub mode: Option<String>,
    pub volcano_code: Option<String>,
    pub mountain_id: Option<String>,
}

/// Hex SHA-256 of a booking token: the only form in which it is stored.
fn booking_token_sha256(token: &str) -> String {
    encode_hex(Sha256::digest(token.as_bytes()).as_slice())
}

/// Registers a trip. Operator only (admin token). An existing `trip_id` is never
/// overwritten (`409`), so a client cannot replace a trip's key, mode, or epochs,
/// nor revive a revoked trip (review #1). The response carries a fresh booking
/// token once; the hiker's device presents it to `devices/activate`.
pub async fn register_trip(anchors: Inject<TrustAnchors>, request: Request) -> ApiResponse {
    if let Err(response) = admin_authorized(&request, anchors.admin_token.as_deref()) {
        return response;
    }
    let payload: TripRegisterHttpRequest = match request.json() {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let Ok(trip_id) = <[u8; 16]>::try_from(payload.trip_id.as_slice()) else {
        return err_json(StatusCode::BAD_REQUEST, "trip_id must be exactly 16 bytes");
    };
    let Ok(k_dev) = <[u8; 16]>::try_from(payload.device_key.as_slice()) else {
        return err_json(StatusCode::BAD_REQUEST, "device_key must be exactly 16 bytes");
    };
    if payload.epoch_end < payload.epoch_start {
        return err_json(StatusCode::BAD_REQUEST, "epoch_end must be >= epoch_start");
    }
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => return err_json(StatusCode::BAD_REQUEST, message),
    };
    let volcano_code = payload
        .volcano_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .unwrap_or("MAR")
        .to_ascii_uppercase();
    let mountain_id = payload
        .mountain_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());

    let booking_token = laravel::str::random(48);
    match trips::insert_trip(
        &trip_id,
        &volcano_code,
        payload.epoch_start,
        payload.epoch_end,
        mode,
        &k_dev,
        mountain_id,
        &booking_token_sha256(&booking_token),
    )
    .await
    {
        Ok(true) => {}
        Ok(false) => return err_json(StatusCode::CONFLICT, "trip_id is already registered"),
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    }

    ok_json(json!({
        "ok": true,
        "trip_id": trip_id,
        "booking_token": booking_token,
        "mode": mode,
        "volcano_code": volcano_code,
        "epoch_start": payload.epoch_start,
        "epoch_end": payload.epoch_end
    }))
}

#[laravel::input]
#[derive(Debug)]
pub struct BundleIngestHttpRequest {
    pub relay_cert_json: String,
    pub batch_seq: u64,
    pub raw_records: Vec<u8>,
    pub relay_signature: Vec<u8>,
    pub mode: Option<String>,
}

#[laravel::input]
#[derive(Debug)]
pub struct EwsReassembleRequest {
    pub fragments: Vec<Vec<u8>>,
}

async fn build_trip_index(now: u64) -> laravel::Result<(TripIndex, HashMap<[u8; 16], OperationalMode>)> {
    let trips = trips::load_trips().await?;
    let now_epoch = epoch_of(now);
    let mut index = TripIndex::new();
    let mut modes = HashMap::new();

    for trip in trips {
        let Ok(trip_id) = <[u8; 16]>::try_from(trip.trip_id.as_slice()) else {
            continue;
        };
        modes.insert(trip_id, db_mode(&trip.mode));

        let Some(device_key) = trip.device_key.as_deref() else {
            continue;
        };
        let Ok(k_dev) = <[u8; 16]>::try_from(device_key) else {
            continue;
        };
        let keys = derive_trip_keys(&k_dev, &trip_id);

        // Clamp the precompute window so a long-running or malformed trip does
        // not explode the pid table.
        let start = u64::try_from(trip.epoch_start)
            .unwrap_or(0)
            .max(now_epoch.saturating_sub(96));
        let end = u64::try_from(trip.epoch_end)
            .unwrap_or(0)
            .min(now_epoch.saturating_add(8));
        if end < start {
            continue;
        }
        index.register_trip_epochs(trip_id, &keys, start, end);
    }

    Ok((index, modes))
}

fn parse_cert_device_id(raw: &str) -> Option<[u8; 16]> {
    let cert: DeviceCert = serde_json::from_str(raw).ok()?;
    Some(cert.device_id)
}

/// Maps a ledger ingest error to the HTTP status the relay should see: oversized
/// bundles are `413`, malformed record lengths are `400` (client error), and
/// trust/revocation failures stay `403`.
fn ledger_error_response(error: gfc_ledger::LedgerError) -> ApiResponse {
    let status = match error {
        gfc_ledger::LedgerError::BundleTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
        gfc_ledger::LedgerError::InvalidPayloadLength { .. } => StatusCode::BAD_REQUEST,
        _ => StatusCode::FORBIDDEN,
    };
    err_json(status, error.to_string())
}

pub async fn ingest_bundle(anchors: Inject<TrustAnchors>, Json(payload): Json<BundleIngestHttpRequest>) -> ApiResponse {
    if payload.raw_records.is_empty() {
        return err_json(StatusCode::BAD_REQUEST, "bundle contains no observation records");
    }
    let Some(device_id) = parse_cert_device_id(&payload.relay_cert_json) else {
        return err_json(StatusCode::BAD_REQUEST, "invalid relay_cert_json");
    };

    let device = match devices::load_device(&device_id).await {
        Ok(Some(row)) => row,
        Ok(None) => {
            return err_json(
                StatusCode::FORBIDDEN,
                "relay device is not activated; activate it first",
            );
        }
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    if device.revoked {
        return err_json(StatusCode::FORBIDDEN, "relay device has been revoked");
    }

    let now = now_secs();
    let revocations = match transparency::latest_revocation().await {
        Ok(Some(list)) => list,
        Ok(None) => empty_revocation(),
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let (trip_index, trip_modes) = match build_trip_index(now).await {
        Ok(index) => index,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    let mut ledger = PresenceLedger::new();
    let upload = BundleUpload {
        relay_cert: &device.cert_json,
        batch_seq: payload.batch_seq,
        raw_records: &payload.raw_records,
        relay_signature: &payload.relay_signature,
    };

    let result = match ledger.ingest_bundle(
        &upload,
        &anchors.root_public_key,
        &anchors.region_cert,
        &revocations,
        &trip_index,
        &NoopTrailLocator,
        &anchors.receipt_signer,
        now,
    ) {
        Ok(result) => result,
        Err(error) => return ledger_error_response(error),
    };

    // Derive the bundle's mode from the trips that produced accepted records,
    // and refuse a bundle that mixes LIVE and SIMULASI.
    let mut bundle_mode: Option<OperationalMode> = None;
    for observation in ledger.observations() {
        let Some(mode) = trip_modes.get(&observation.trip_id).copied() else {
            continue;
        };
        match bundle_mode {
            None => bundle_mode = Some(mode),
            Some(existing) if existing != mode => {
                return err_json(StatusCode::UNPROCESSABLE_ENTITY, "bundle mixes LIVE and SIMULASI trips");
            }
            _ => {}
        }
    }

    let requested_mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => return err_json(StatusCode::BAD_REQUEST, message),
    };
    let mode = bundle_mode.unwrap_or(requested_mode);
    let accepted = ledger.observations().to_vec();
    let accepted_count = u64::try_from(accepted.len()).unwrap_or(u64::MAX);

    let inserted = match db::transaction(async |_tx| {
        observations::persist_bundle(mode, &accepted, &result.rejected, &result.receipt, payload.batch_seq).await
    })
    .await
    {
        Ok(inserted) => inserted,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    let total = match db::query!("SELECT COUNT(*) FROM presence_observations")
        .scalar::<i64>()
        .await
    {
        Ok(value) => value.unwrap_or(0),
        Err(_) => -1,
    };

    ok_json(json!({
        "ok": true,
        "mode": mode,
        "newly_inserted": inserted,
        "idempotent_replays": accepted_count.saturating_sub(inserted),
        "accepted_count": accepted_count,
        "rejected": result.rejected,
        "receipt": result.receipt,
        "total_persisted_records": total,
    }))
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
    /// SIMULASI only. LIVE takes the level text from MAGMA; a value sent here must
    /// equal it byte for byte.
    pub level_text: Option<String>,
    /// SIMULASI only. LIVE takes the recommendation from MAGMA; a value sent here
    /// must equal it byte for byte.
    pub recommendation_text: Option<String>,
    pub magma_published_at: u64,
    /// SIMULASI only (replays); LIVE uses the poller's fetch time.
    pub gfc_fetched_at: Option<u64>,
    /// SIMULASI only (replays); LIVE uses the server clock.
    pub gfc_signed_at: Option<u64>,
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

pub async fn issue_alert(anchors: Inject<TrustAnchors>, hub: Inject<MagmaHub>, request: Request) -> ApiResponse {
    if let Err(response) = admin_authorized(&request, anchors.admin_token.as_deref()) {
        return response;
    }
    let payload: AlertIssueHttpRequest = match request.json() {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let mode = match resolve_alert_mode(payload.mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => return err_json(StatusCode::BAD_REQUEST, message),
    };

    let now = now_secs();
    let draft = match mode {
        // LIVE: every official field comes from the MAGMA poller, verbatim, and the
        // times from the server. Admin input may only repeat MAGMA's text exactly
        // (CLAUDE.md §2.2, §6.2, §10.2).
        AlertMode::Live => {
            let live = match live_volcano(&hub, Some(&payload.volcano_code)) {
                Ok(live) => live,
                Err(response) => return response,
            };
            let differs = |sent: &Option<String>, official: &str| sent.as_deref().is_some_and(|text| text != official);
            if differs(&payload.level_text, &live.level_text)
                || differs(&payload.recommendation_text, &live.recommendation_text)
                || differs(&payload.source, live.source)
            {
                return err_json(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "mode LIVE hanya menandatangani teks MAGMA apa adanya; level_text/recommendation_text/source berbeda dari data MAGMA",
                );
            }
            UnsignedAlert {
                alert_id: payload.alert_id,
                mode,
                source: live.source.to_owned(),
                volcano_code: live.code,
                level_text: live.level_text,
                recommendation_text: live.recommendation_text,
                magma_published_at: payload.magma_published_at,
                gfc_fetched_at: live.fetched_at,
                gfc_signed_at: now,
                ttl_secs: payload.ttl_secs,
                zone_ref: payload.zone_ref,
            }
        }
        AlertMode::Simulasi => {
            if payload
                .source
                .as_deref()
                .is_some_and(|source| source != SIMULATION_SOURCE)
            {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "peringatan SIMULASI selalu bersumber simulasi; jangan memakai nama sumber resmi",
                );
            }
            let (Some(level_text), Some(recommendation_text)) = (payload.level_text, payload.recommendation_text)
            else {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "level_text dan recommendation_text wajib untuk peringatan SIMULASI",
                );
            };
            UnsignedAlert {
                alert_id: payload.alert_id,
                mode,
                source: SIMULATION_SOURCE.to_owned(),
                volcano_code: payload.volcano_code,
                level_text,
                recommendation_text,
                magma_published_at: payload.magma_published_at,
                gfc_fetched_at: payload.gfc_fetched_at.unwrap_or(now),
                gfc_signed_at: payload.gfc_signed_at.unwrap_or(now),
                ttl_secs: payload.ttl_secs,
                zone_ref: payload.zone_ref,
            }
        }
    };

    let signed = match SignedAlert::sign(&anchors.receipt_signer, draft) {
        Ok(alert) => alert,
        Err(error) => return err_json(StatusCode::UNPROCESSABLE_ENTITY, error.to_string()),
    };
    let signed_alert_json = match serde_json::to_string(&signed) {
        Ok(serialized) => serialized,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    // Payload EWS ringkas 77 byte (ADR-0005) dipecah menjadi 7 fragmen 11 byte.
    // Ditandatangani otoritas yang sama dengan `SignedAlert`; fragmen disimpan
    // sekali sehingga `/sync` dan pemancar EWS tidak menghitung ulang.
    let ews_payload = match signed.ews_payload(&anchors.receipt_signer) {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::UNPROCESSABLE_ENTITY, error.to_string()),
    };
    let ews_fragments = match split_ews_payload(&ews_payload) {
        Ok(fragments) => fragments,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    let mut hasher = Sha256::new();
    hasher.update(signed.canonical_bytes());
    let mut payload_sha256 = [0u8; 32];
    payload_sha256.copy_from_slice(hasher.finalize().as_slice());

    let event = TransparencyEvent::AlertSigned {
        alert_id: signed.alert_id.clone(),
        volcano_code: signed.volcano_code.clone(),
        mode: signed.mode.as_str().to_owned(),
        payload_sha256,
    };
    let alert_id = signed.alert_id.clone();
    let mode_label = mode.as_str();
    let audit_details = json!({
        "volcano_code": signed.volcano_code,
        "mode": mode_label,
        "ttl_secs": signed.ttl_secs,
    });

    let outcome = db::transaction(async |_tx| {
        if !alerts::insert_alert(&signed).await? {
            // The id is taken: keep the stored alert as the only one served and
            // logged under it, and write nothing.
            return Ok::<bool, laravel::Error>(false);
        }
        alerts::insert_fragments(&alert_id, &ews_fragments).await?;
        transparency::append(&event, now).await?;
        audits::insert_audit("admin", "alert.issue", mode_label, Some(&alert_id), audit_details).await?;
        Ok(true)
    })
    .await;
    match outcome {
        Ok(true) => {}
        Ok(false) => {
            return err_json(
                StatusCode::CONFLICT,
                "alert_id already exists; issue the new alert under a new alert_id",
            );
        }
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    }

    let active_alert_count =
        match db::query!("SELECT COUNT(*) FROM signed_alerts WHERE (gfc_signed_at + ttl_secs) >= {now}")
            .scalar::<i64>()
            .await
        {
            Ok(value) => value.unwrap_or(0),
            Err(_) => -1,
        };
    let fragments_hex: Vec<String> = ews_fragments.iter().map(|f| encode_hex(f)).collect();
    let alert_ref = ews_payload[5..13].to_vec();

    ok_json(json!({
        "ok": true,
        "signed_alert": signed,
        "signed_alert_json": signed_alert_json,
        "signer_public_key": anchors.receipt_signer.public_key().to_vec(),
        "ews_payload_hex": encode_hex(&ews_payload),
        "ews_fragments": fragments_hex,
        "ews_alert_ref": encode_hex(&alert_ref),
        "active_alert_count": active_alert_count,
    }))
}

pub async fn verify_alert(
    anchors: Inject<TrustAnchors>,
    Json(payload): Json<AlertVerifyHttpRequest>,
) -> Json<serde_json::Value> {
    let expected_mode = match resolve_alert_mode(payload.expected_mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => {
            return Json(json!({
                "ok": false,
                "error": message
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
        None => anchors.receipt_signer.public_key(),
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

pub async fn active_alerts(
    anchors: Inject<TrustAnchors>,
    Query(query): Query<ActiveAlertsQuery>,
) -> Json<serde_json::Value> {
    let expected_mode = match resolve_alert_mode(query.mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => {
            return Json(json!({
                "ok": false,
                "error": message
            }));
        }
    };
    let now_unix = query.now_unix.unwrap_or_else(now_secs);
    let volcano_filter = query
        .volcano_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty());

    let stored = match alerts::list_active(expected_mode, volcano_filter, now_unix).await {
        Ok(alerts) => alerts,
        Err(error) => {
            return Json(json!({
                "ok": false,
                "error": error.to_string()
            }));
        }
    };

    let mut items: Vec<serde_json::Value> = Vec::with_capacity(stored.len());
    for alert in &stored {
        let fragments = match alerts::list_fragments(&alert.alert_id).await {
            Ok(fragments) => fragments,
            Err(error) => {
                return Json(json!({ "ok": false, "error": error.to_string() }));
            }
        };
        let fragments_hex: Vec<String> = fragments.iter().map(|f| encode_hex(f)).collect();
        let signed_alert_json = serde_json::to_string(alert).unwrap_or_default();
        items.push(json!({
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
            "ews_fragments": fragments_hex,
            "ews_fragment_len": gfc_protocol::EWS_FRAGMENT_LEN,
        }));
    }

    Json(json!({
        "ok": true,
        "mode": expected_mode,
        "now_unix": now_unix,
        "signer_public_key": anchors.receipt_signer.public_key().to_vec(),
        "count": items.len(),
        "alerts": items,
    }))
}

/// `GET /v1/gfc/alerts/{id}/fragments` — returns the 7 stored compact-EWS
/// fragments for a signed alert, plus the reassembled 77-byte payload, so an
/// offline relay can transmit or verify without recomputing anything.
pub async fn alert_fragments(request: Request) -> ApiResponse {
    let alert_id: String = match request.route_as("id") {
        Ok(alert_id) => alert_id,
        Err(error) => return err_json(StatusCode::NOT_FOUND, error.to_string()),
    };
    let fragments = match alerts::list_fragments(&alert_id).await {
        Ok(fragments) => fragments,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    if fragments.is_empty() {
        return err_json(StatusCode::NOT_FOUND, "no fragments stored for alert_id");
    }
    let payload = match reassemble_ews_fragments(&fragments) {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let fragments_hex: Vec<String> = fragments.iter().map(|f| encode_hex(f)).collect();
    ok_json(json!({
        "ok": true,
        "alert_id": alert_id,
        "count": fragments.len(),
        "fragment_len": gfc_protocol::EWS_FRAGMENT_LEN,
        "fragments": fragments_hex,
        "ews_payload_hex": encode_hex(&payload),
        "ews_alert_ref": encode_hex(&payload[5..13]),
    }))
}

#[laravel::input]
#[derive(Debug)]
pub struct DeviceActivateRequest {
    pub trip_id: Option<Vec<u8>>,
    pub device_id: Vec<u8>,
    pub p256_public_key: Vec<u8>,
    pub booking_token: Option<String>,
    pub kind: Option<String>,
}

/// Activates a device. Who may do it (review #1):
///
/// - an operator with the admin token, for either kind (e.g. at the basecamp);
/// - a hiker's own device with the trip's `booking_token`.
///
/// An `Authorization` header that is present but wrong is refused and never falls
/// back to the booking-token path. A `krb_resident` device needs the operator.
/// An existing `device_id` can only be re-activated with the same key (`409`
/// otherwise).
pub async fn activate_device(anchors: Inject<TrustAnchors>, request: Request) -> ApiResponse {
    let operator = if request.header("authorization").is_some() {
        if let Err(response) = admin_authorized(&request, anchors.admin_token.as_deref()) {
            return response;
        }
        true
    } else {
        false
    };
    let payload: DeviceActivateRequest = match request.json() {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let Ok(device_id) = <[u8; 16]>::try_from(payload.device_id.as_slice()) else {
        return err_json(StatusCode::BAD_REQUEST, "device_id must be exactly 16 bytes");
    };

    let kind = payload
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .unwrap_or("hiker");
    if kind != "hiker" && kind != "krb_resident" {
        return err_json(StatusCode::BAD_REQUEST, "kind must be \"hiker\" or \"krb_resident\"");
    }

    // `hiker` devices are bound to a live trip; `krb_resident` devices are not.
    let trip_id: Option<[u8; 16]> = if kind == "hiker" {
        let raw = payload.trip_id.as_deref().filter(|raw| !raw.is_empty());
        let Some(raw) = raw else {
            return err_json(StatusCode::BAD_REQUEST, "trip_id is required for hiker devices");
        };
        let Ok(trip_id) = <[u8; 16]>::try_from(raw) else {
            return err_json(StatusCode::BAD_REQUEST, "trip_id must be exactly 16 bytes");
        };
        match trips::trip_revoked(&trip_id).await {
            Ok(Some(false)) => {}
            Ok(Some(true)) => {
                return err_json(StatusCode::FORBIDDEN, "trip has been revoked");
            }
            Ok(None) => {
                return err_json(StatusCode::NOT_FOUND, "trip is not registered");
            }
            Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        }
        if !operator {
            let Some(token) = payload
                .booking_token
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
            else {
                return err_json(
                    StatusCode::UNAUTHORIZED,
                    "booking_token or operator Authorization is required",
                );
            };
            let stored = match trips::booking_token_hash(&trip_id).await {
                Ok(stored) => stored,
                Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
            };
            let presented = booking_token_sha256(token);
            let matches = stored.is_some_and(|stored| bool::from(stored.as_bytes().ct_eq(presented.as_bytes())));
            if !matches {
                return err_json(StatusCode::FORBIDDEN, "invalid booking token for this trip");
            }
        }
        Some(trip_id)
    } else {
        if !operator {
            return err_json(
                StatusCode::UNAUTHORIZED,
                "krb_resident devices are activated by an operator (Authorization required)",
            );
        }
        if payload.trip_id.as_deref().is_some_and(|raw| !raw.is_empty()) {
            return err_json(
                StatusCode::BAD_REQUEST,
                "trip_id must be omitted for krb_resident devices",
            );
        }
        None
    };

    let now = now_secs();
    let region_id = anchors.region_cert.region_id.clone();
    let cert = match DeviceCert::issue(
        &anchors.region_signer,
        device_id,
        &region_id,
        payload.p256_public_key,
        now,
        now.saturating_add(DEVICE_CERT_TTL_SECS),
    ) {
        Ok(cert) => cert,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let public_key = cert.device_p256_public_key.clone();

    let event = TransparencyEvent::DeviceRegistered {
        device_id,
        region_id: region_id.clone(),
    };
    let audit_details = json!({
        "trip_id": trip_id,
        "region_id": region_id,
        "kind": kind,
    });
    let audit_target = format!("device:{}", encode_hex(&device_id));

    let actor = if operator { "admin" } else { "booking" };
    let outcome = db::transaction(async |_tx| {
        if !devices::activate_device(&device_id, kind, &public_key, &cert, trip_id.as_ref()).await? {
            // Nothing written: leave the transaction empty and report the conflict.
            return Ok::<bool, laravel::Error>(false);
        }
        transparency::append(&event, now).await?;
        audits::insert_audit(actor, "device.activate", "SYSTEM", Some(&audit_target), audit_details).await?;
        Ok(true)
    })
    .await;
    match outcome {
        Ok(true) => {}
        Ok(false) => {
            return err_json(
                StatusCode::CONFLICT,
                "device_id is already registered with another key, kind or trip, or has been revoked",
            );
        }
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    }

    ok_json(json!({
        "ok": true,
        "device_id": device_id,
        "trip_id": trip_id,
        "region_id": region_id,
        "kind": kind,
        "cert": cert,
    }))
}

/// Query parameters for `/v1/gfc/sync`. Deliberately has no `mode`: the active
/// mode is server configuration (`GFC_OPERATING_MODE`), never client input.
#[laravel::query]
#[derive(Debug, Default)]
pub struct SyncQuery {
    pub volcano_code: Option<String>,
}

pub async fn sync(anchors: Inject<TrustAnchors>, Query(query): Query<SyncQuery>, request: Request) -> ApiResponse {
    let Some(device_id_hex) = request.header("x-gfc-device-id") else {
        return err_json(StatusCode::UNAUTHORIZED, "missing X-GFC-Device-Id header");
    };
    let Some(device_id_bytes) = decode_hex(device_id_hex) else {
        return err_json(StatusCode::BAD_REQUEST, "X-GFC-Device-Id must be hex");
    };
    let Ok(device_id) = <[u8; 16]>::try_from(device_id_bytes.as_slice()) else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "X-GFC-Device-Id must be 16 bytes (32 hex chars)",
        );
    };
    let Some(timestamp_raw) = request.header("x-gfc-timestamp") else {
        return err_json(StatusCode::UNAUTHORIZED, "missing X-GFC-Timestamp header");
    };
    let Ok(timestamp) = timestamp_raw.trim().parse::<u64>() else {
        return err_json(StatusCode::BAD_REQUEST, "X-GFC-Timestamp must be unix seconds");
    };
    let Some(signature_hex) = request.header("x-gfc-signature") else {
        return err_json(StatusCode::UNAUTHORIZED, "missing X-GFC-Signature header");
    };
    let Some(signature) = decode_hex(signature_hex) else {
        return err_json(StatusCode::BAD_REQUEST, "X-GFC-Signature must be hex");
    };

    let now = now_secs();
    if timestamp.abs_diff(now) > MAX_SYNC_SKEW_SECS {
        return err_json(StatusCode::UNAUTHORIZED, "X-GFC-Timestamp is outside the allowed skew");
    }

    let device = match devices::load_device(&device_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return err_json(StatusCode::FORBIDDEN, "device is not activated"),
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    if device
        .cert_json
        .verify_chain(&anchors.root_public_key, &anchors.region_cert, now)
        .is_err()
    {
        return err_json(StatusCode::FORBIDDEN, "device certificate is not valid");
    }

    let mut message = Vec::with_capacity(29);
    message.extend_from_slice(b"GFC/v1/sync");
    message.extend_from_slice(&device_id);
    message.extend_from_slice(&timestamp.to_be_bytes());
    if device.cert_json.verify_device_signature(&message, &signature).is_err() {
        return err_json(StatusCode::UNAUTHORIZED, "invalid device signature");
    }

    // The active mode comes from server configuration only (never the query,
    // header, or body), so a client cannot promote itself to LIVE.
    let mode = anchors.operating_mode;
    let alert_mode = match mode {
        OperationalMode::Live => AlertMode::Live,
        OperationalMode::Simulasi => AlertMode::Simulasi,
    };
    let volcano_filter = query
        .volcano_code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty());

    let active = match alerts::list_active(alert_mode, volcano_filter, now).await {
        Ok(alerts) => alerts,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let revocation = match transparency::latest_revocation().await {
        Ok(list) => list,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let hazard_zones = match zones::list_zones(mode).await {
        Ok(zones) => zones,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    // A revoked device still authenticates (it holds its P-256 key) but is told
    // so via `device_status` rather than being locked out of its own trust state.
    let mut device_revoked = device.revoked;
    if let Some(list) = &revocation {
        if list.revoked_device_ids.contains(&device_id) {
            device_revoked = true;
        }
        if let Some(trip_id) = device
            .trip_id
            .as_deref()
            .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
            && list.revoked_trip_ids.contains(&trip_id)
        {
            device_revoked = true;
        }
    }

    // Each active alert is served verbatim (SignedAlert as-is) alongside its 7
    // stored compact-EWS fragments, in a stable order (gfc_signed_at DESC,
    // alert_id ASC). Arrays are always present, never null or omitted.
    let mut active_alerts = Vec::with_capacity(active.len());
    let mut ews_fragments = Vec::with_capacity(active.len());
    for alert in &active {
        let fragments = match alerts::list_fragments(&alert.alert_id).await {
            Ok(fragments) => fragments,
            Err(error) => {
                return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string());
            }
        };
        let fragments_hex: Vec<String> = fragments.iter().map(|f| encode_hex(f)).collect();
        active_alerts.push(json!(alert));
        ews_fragments.push(json!({
            "alert_id": alert.alert_id.clone(),
            "fragment_len": gfc_protocol::EWS_FRAGMENT_LEN,
            "fragments": fragments_hex,
        }));
    }

    let regions = vec![json!({
        "region_id": anchors.region_cert.region_id.clone(),
        "region_cert": &anchors.region_cert,
        "root_public_key_hex": encode_hex(&anchors.root_public_key),
    })];

    ok_json(json!({
        "ok": true,
        "server_time": now,
        "mode": mode,
        "active_alerts": active_alerts,
        "ews_fragments": ews_fragments,
        // The alert signer is the receipt/EWS key, not the offline root key.
        // Clients need it to verify `SignedAlert` offline, so it travels with
        // every sync response.
        "signer_public_key_hex": encode_hex(&anchors.receipt_signer.public_key()),
        "revocation": {
            "seq_no": revocation.as_ref().map(|list| list.seq_no),
            "list": revocation,
            "device_status": if device_revoked { "revoked" } else { "ok" },
            "device_id_hex": encode_hex(&device_id),
        },
        "hazard_zones": hazard_zones,
        "regions": regions,
        // The path-graph version is only known once a trail graph is released;
        // until then the field is present but always null (see docs/contracts).
        "graph_version": serde_json::Value::Null,
    }))
}

pub async fn audit_log(anchors: Inject<TrustAnchors>) -> ApiResponse {
    let entries = match transparency::load_entries().await {
        Ok(entries) => entries,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let now = now_secs();
    let head_hash = entries.last().map_or(GENESIS_PREV_HASH, |entry| entry.entry_hash);
    let tree_size = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    let mut sth = SignedTreeHead {
        tree_size,
        head_hash,
        signed_at: now,
        signature: Vec::new(),
    };
    sth.signature = match anchors.root_signer.sign(&sth.canonical_bytes()) {
        Ok(signature) => signature,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };
    let chain_valid = verify_chain(&entries, &sth, &anchors.root_public_key).is_ok();

    let revocation = match transparency::latest_revocation().await {
        Ok(list) => list,
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    let mut rejection_counts = serde_json::Map::new();
    for mode in [OperationalMode::Live, OperationalMode::Simulasi] {
        let counts = match audits::rejection_counts(mode).await {
            Ok(counts) => counts,
            Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
        };
        let mapped: serde_json::Map<String, serde_json::Value> = counts
            .into_iter()
            .map(|(reason, count)| (reason, json!(count)))
            .collect();
        rejection_counts.insert(mode_str(mode).to_owned(), serde_json::Value::Object(mapped));
    }

    ok_json(json!({
        "ok": true,
        "entries": entries,
        "signed_tree_head": sth,
        "chain_valid": chain_valid,
        "revocation": revocation,
        "rejection_counts": rejection_counts,
        "server_time": now,
    }))
}

#[laravel::input]
#[derive(Debug)]
pub struct RevocationPublishRequest {
    pub seq_no: Option<u64>,
    pub revoked_device_ids: Vec<String>,
    pub revoked_trip_ids: Vec<String>,
}

pub async fn publish_revocation(anchors: Inject<TrustAnchors>, request: Request) -> ApiResponse {
    if let Err(response) = admin_authorized(&request, anchors.admin_token.as_deref()) {
        return response;
    }
    let payload: RevocationPublishRequest = match request.json() {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };

    let mut device_ids = BTreeSet::new();
    for raw in &payload.revoked_device_ids {
        let Some(bytes) = decode_hex(raw) else {
            return err_json(StatusCode::BAD_REQUEST, "revoked_device_ids entries must be hex");
        };
        match <[u8; 16]>::try_from(bytes.as_slice()) {
            Ok(id) => {
                device_ids.insert(id);
            }
            Err(_) => {
                return err_json(StatusCode::BAD_REQUEST, "each revoked device id must be 16 bytes");
            }
        }
    }
    let mut trip_ids = BTreeSet::new();
    for raw in &payload.revoked_trip_ids {
        let Some(bytes) = decode_hex(raw) else {
            return err_json(StatusCode::BAD_REQUEST, "revoked_trip_ids entries must be hex");
        };
        match <[u8; 16]>::try_from(bytes.as_slice()) {
            Ok(id) => {
                trip_ids.insert(id);
            }
            Err(_) => {
                return err_json(StatusCode::BAD_REQUEST, "each revoked trip id must be 16 bytes");
            }
        }
    }

    // Each list is a full snapshot (ingest and /sync read only the latest), so a
    // new list carries every id the previous one revoked: revocation is never
    // undone by publishing a list that forgets an id. The table lock keeps two
    // publishers from both extending the same old list.
    let now = now_secs();
    let requested_seq = payload.seq_no;
    let outcome = db::transaction(async |_tx| {
        transparency::lock_revocations().await?;
        let previous = transparency::latest_revocation().await?;
        let mut all_devices = device_ids.clone();
        let mut all_trips = trip_ids.clone();
        let mut next_seq = 1;
        if let Some(previous) = &previous {
            all_devices.extend(previous.revoked_device_ids.iter().copied());
            all_trips.extend(previous.revoked_trip_ids.iter().copied());
            next_seq = previous.seq_no.saturating_add(1);
        }
        let seq_no = match requested_seq {
            Some(seq_no) if seq_no < next_seq => return Ok::<_, laravel::Error>(Err(next_seq)),
            Some(seq_no) => seq_no,
            None => next_seq,
        };
        let list = RevocationList::issue(&anchors.root_signer, seq_no, now, all_devices, all_trips)
            .map_err(|error| laravel::Error::msg(error.to_string()))?;

        // Mirror the list onto the rows activation and ingest consult directly.
        for device_id in &list.revoked_device_ids {
            devices::revoke_device(device_id).await?;
        }
        for trip_id in &list.revoked_trip_ids {
            trips::mark_revoked(trip_id).await?;
        }

        let event = TransparencyEvent::RevocationPublished {
            seq_no: list.seq_no,
            revoked_devices: u32::try_from(list.revoked_device_ids.len()).unwrap_or(u32::MAX),
            revoked_trips: u32::try_from(list.revoked_trip_ids.len()).unwrap_or(u32::MAX),
        };
        let audit_target = format!("revocation:{}", list.seq_no);
        transparency::insert_revocation(&list).await?;
        transparency::append(&event, now).await?;
        audits::insert_audit(
            "admin",
            "revocation.publish",
            "SYSTEM",
            Some(&audit_target),
            json!({
                "newly_requested_devices": device_ids.len(),
                "newly_requested_trips": trip_ids.len(),
                "revoked_devices": list.revoked_device_ids.len(),
                "revoked_trips": list.revoked_trip_ids.len(),
            }),
        )
        .await?;
        Ok(Ok(list))
    })
    .await;
    let list = match outcome {
        Ok(Ok(list)) => list,
        Ok(Err(next_seq)) => {
            return err_json(
                StatusCode::CONFLICT,
                format!("seq_no must be at least {next_seq}, the next revocation list number"),
            );
        }
        Err(error) => return err_json(StatusCode::INTERNAL_SERVER_ERROR, error.to_string()),
    };

    ok_json(json!({
        "ok": true,
        "revocation": list,
    }))
}

#[laravel::input]
#[derive(Debug)]
pub struct BatteryPointInput {
    pub t_unix: i64,
    pub level_pct: f32,
    pub duty_mode: Option<i32>,
    pub duty_mode_name: Option<String>,
    pub temp_c: Option<f32>,
    pub rssi_dbm: Option<f32>,
}

#[laravel::input]
#[derive(Debug)]
pub struct BatteryForecastHttpRequest {
    pub trip_id: Option<String>,
    pub mode: Option<String>,
    pub history: Option<Vec<BatteryPointInput>>,
    pub planned_duty_modes: Option<Vec<i32>>,
    pub planned_duty_mode_names: Option<Vec<String>>,
    pub horizon_minutes: Option<i32>,
}

/// Public: reports whether the ML service answers and which models it loaded.
/// The socket path and raw error text stay in the server log (finding: internal
/// details must not reach clients).
pub async fn ml_health(ml: Inject<MlGateway>) -> ApiResponse {
    let status = ml_health_status(&ml).await;
    if let Some(error) = status.error.as_deref() {
        tracing::warn!(status = %status.status, error = %error, "ML health check did not succeed");
    }
    ok_json(json!({
        "ok": true,
        "available": status.available,
        "status": status.status,
        "models": status.models,
    }))
}

/// Battery forecast. A forecast from `history` the client sends itself is public.
/// Reading a trip's history from the ledger (`trip_id` without `history`) is posko
/// data, so it needs the admin token.
pub async fn forecast_battery(anchors: Inject<TrustAnchors>, ml: Inject<MlGateway>, request: Request) -> ApiResponse {
    let payload: BatteryForecastHttpRequest = match request.json() {
        Ok(payload) => payload,
        Err(error) => return err_json(StatusCode::BAD_REQUEST, error.to_string()),
    };
    let mode = match resolve_mode(payload.mode.as_deref()) {
        Ok(mode) => mode,
        Err(message) => return err_json(StatusCode::BAD_REQUEST, message),
    };

    let trip_label = payload
        .trip_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or("anonymous-trip")
        .to_owned();

    let mut history_points = Vec::new();
    if let Some(raw_history) = payload.history.as_ref().filter(|items| !items.is_empty()) {
        if raw_history.len() > 512 {
            return err_json(StatusCode::BAD_REQUEST, "history cannot exceed 512 points");
        }
        for item in raw_history {
            if item.t_unix < 0 || !item.level_pct.is_finite() {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "each battery point requires non-negative t_unix and finite level_pct",
                );
            }
            if let Some(temp_c) = item.temp_c
                && !temp_c.is_finite()
            {
                return err_json(StatusCode::BAD_REQUEST, "temp_c must be finite");
            }
            if let Some(rssi_dbm) = item.rssi_dbm
                && !rssi_dbm.is_finite()
            {
                return err_json(StatusCode::BAD_REQUEST, "rssi_dbm must be finite");
            }
            let Some(duty_mode) = resolve_duty_mode_code(item.duty_mode, item.duty_mode_name.as_deref()) else {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "each battery point requires a valid duty_mode (0..5) or duty_mode_name",
                );
            };
            history_points.push(BatteryPoint {
                t_unix: item.t_unix,
                level_pct: item.level_pct.clamp(0.0, 100.0),
                duty_mode,
                temp_c: item.temp_c,
                rssi_dbm: item.rssi_dbm,
            });
        }
    } else if let Some(raw_trip) = payload.trip_id.as_deref() {
        if let Err(response) = admin_authorized(&request, anchors.admin_token.as_deref()) {
            return response;
        }
        let Some(trip_bytes) = decode_hex(raw_trip) else {
            return err_json(
                StatusCode::BAD_REQUEST,
                "trip_id must be 32 hex chars when history is omitted",
            );
        };
        let Ok(trip_id) = <[u8; 16]>::try_from(trip_bytes.as_slice()) else {
            return err_json(StatusCode::BAD_REQUEST, "trip_id must be 16 bytes (32 hex chars)");
        };
        let rows = match observations::load_trip_battery_history(&trip_id, mode, 512).await {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(error = %error, "loading battery history failed");
                return err_json(StatusCode::INTERNAL_SERVER_ERROR, "battery history is unavailable");
            }
        };
        if rows.is_empty() {
            return err_json(
                StatusCode::NOT_FOUND,
                "no verified battery observations found for trip in this mode",
            );
        }
        history_points.extend(
            rows.into_iter()
                .map(|row| observation_to_battery_point(row.rx_time, row.rssi, row.status_bits)),
        );
    } else {
        return err_json(
            StatusCode::BAD_REQUEST,
            "provide either history points or a persisted hex trip_id",
        );
    }

    let mut planned_duty_modes = Vec::new();
    if let Some(codes) = payload.planned_duty_modes.as_ref() {
        for &code in codes {
            let Some(valid) = resolve_duty_mode_code(Some(code), None) else {
                return err_json(StatusCode::BAD_REQUEST, "planned_duty_modes values must be 0..5");
            };
            planned_duty_modes.push(valid);
        }
    } else if let Some(names) = payload.planned_duty_mode_names.as_ref() {
        for name in names {
            let Some(valid) = resolve_duty_mode_code(None, Some(name)) else {
                return err_json(
                    StatusCode::BAD_REQUEST,
                    "planned_duty_mode_names must be Camp, Trek, Burst, Siaga, Cadangan, or Gateway",
                );
            };
            planned_duty_modes.push(valid);
        }
    }

    let horizon_minutes = payload
        .horizon_minutes
        .unwrap_or(DEFAULT_HORIZON_MINUTES)
        .clamp(STEP_MINUTES, MAX_HORIZON_MINUTES);

    let req = BatteryRequest {
        trip_id: trip_label,
        history: history_points,
        planned_duty_modes,
        horizon_minutes,
    };

    let forecast = forecast_battery_or_fallback(&ml, req).await;
    ok_json(json!({
        "ok": true,
        "mode": mode,
        "forecast": forecast,
    }))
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
    fn missing_or_blank_mode_resolves_to_simulasi_never_live() {
        assert_eq!(resolve_mode(None), Ok(OperationalMode::Simulasi));
        assert_eq!(resolve_mode(Some("")), Ok(OperationalMode::Simulasi));
        assert_eq!(resolve_mode(Some("   ")), Ok(OperationalMode::Simulasi));
        assert_eq!(resolve_mode(Some("  simulasi  ")), Ok(OperationalMode::Simulasi));
        assert_eq!(resolve_mode(Some("SIMULATION")), Ok(OperationalMode::Simulasi));
        assert_eq!(resolve_mode(Some("LIVE")), Ok(OperationalMode::Live));
        assert!(resolve_mode(Some("SIMLASI_TYPO")).is_err());

        assert_eq!(resolve_alert_mode(None), Ok(AlertMode::Simulasi));
        assert_eq!(resolve_alert_mode(Some("")), Ok(AlertMode::Simulasi));
        assert_eq!(resolve_alert_mode(Some("  ")), Ok(AlertMode::Simulasi));
        assert_eq!(resolve_alert_mode(Some("LIVE")), Ok(AlertMode::Live));
        assert!(resolve_alert_mode(Some("SIMLASI_TYPO")).is_err());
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
