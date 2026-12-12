//! Client helpers for battery forecasting over `gfc-rpc` with transparent
//! rule-based fallback when the Python ML service is unavailable (DESIGN.md §12).

use gfc_protocol::battery_pct_from_level;
use gfc_rpc::pb::{BatteryForecast, BatteryPoint, BatteryRequest, HealthRequest};
use gfc_rpc::{DutyMode, duty_mode_name, parse_duty_mode};
use serde::Serialize;

use crate::config::ml::MlGateway;

pub const STEP_MINUTES: i32 = 15;
pub const DEFAULT_HORIZON_MINUTES: i32 = 720;
pub const MAX_HORIZON_MINUTES: i32 = 2880;
pub const CUTOFF_SOC: f32 = 5.0;

#[derive(Debug, Clone, Serialize)]
pub struct BatteryForecastResult {
    pub trip_id: String,
    pub model: String,
    pub fallback: bool,
    pub ml_available: bool,
    pub step_minutes: i32,
    pub horizon_minutes: i32,
    pub last_t_unix: i64,
    pub last_soc_pct: f32,
    pub planned_duty_modes: Vec<String>,
    pub p10: Vec<f32>,
    pub p50: Vec<f32>,
    pub p90: Vec<f32>,
    pub empty_eta_unix_p10: Option<i64>,
    pub empty_eta_unix_p50: Option<i64>,
    pub empty_eta_unix_p90: Option<i64>,
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MlHealthStatus {
    pub available: bool,
    pub status: String,
    pub models: Vec<String>,
    pub socket: String,
    pub error: Option<String>,
}

/// Converts a raw `status_bits` byte from `presence_observations` into a `BatteryPoint`.
#[must_use]
pub fn observation_to_battery_point(t_unix: i64, rssi: i16, status_bits: i16) -> BatteryPoint {
    let bits = u8::try_from(status_bits.clamp(0, 255)).unwrap_or(0);
    let battery_level = bits & 0b111;
    let level_pct = f32::from(battery_pct_from_level(battery_level));
    let sos = (bits & (1 << 6)) != 0;
    let moving = (bits & (1 << 5)) != 0;

    let duty_mode = if battery_level <= 1 {
        DutyMode::Cadangan
    } else if sos {
        DutyMode::Siaga
    } else if moving {
        DutyMode::Trek
    } else {
        DutyMode::Camp
    };

    BatteryPoint {
        t_unix,
        level_pct,
        duty_mode: duty_mode as i32,
        temp_c: None,
        rssi_dbm: Some(f32::from(rssi)),
    }
}

/// Parses a duty mode from either a JSON integer (`0..=5`) or a string name.
#[must_use]
pub fn resolve_duty_mode_code(code: Option<i32>, name: Option<&str>) -> Option<i32> {
    if let Some(c) = code
        && DutyMode::try_from(c).is_ok()
    {
        return Some(c);
    }
    if let Some(raw) = name {
        return parse_duty_mode(raw).map(|m| m as i32);
    }
    None
}

const fn fallback_drain_per_step(mode: DutyMode) -> f32 {
    match mode {
        DutyMode::Cadangan => 0.30,
        DutyMode::Camp => 0.375,
        DutyMode::Siaga => 0.625,
        DutyMode::Trek => 1.125,
        DutyMode::Gateway => 1.625,
        DutyMode::Burst => 2.125,
    }
}

fn compute_eta_unix(curve: &[f32], last_soc: f32, last_t_unix: i64, step_minutes: i32) -> Option<i64> {
    if last_soc <= CUTOFF_SOC {
        return Some(last_t_unix);
    }
    let step_secs = i64::from(step_minutes) * 60;
    for (idx, &soc) in curve.iter().enumerate() {
        if soc <= CUTOFF_SOC {
            let prev_soc = if idx == 0 { last_soc } else { curve[idx - 1] };
            let denom = (prev_soc - soc).max(1e-6);
            let frac = ((prev_soc - CUTOFF_SOC) / denom).clamp(0.0, 1.0);
            let steps = idx as f64 + f64::from(frac);
            #[allow(clippy::cast_possible_truncation)]
            let delta_secs = (steps * step_secs as f64).round() as i64;
            return Some(last_t_unix.saturating_add(delta_secs));
        }
    }
    None
}

fn normalize_planned_labels(req: &BatteryRequest, steps: usize, default_mode: i32) -> Vec<String> {
    let mut modes = req.planned_duty_modes.clone();
    if modes.is_empty() {
        modes.push(default_mode);
    }
    let last_mode = *modes.last().unwrap_or(&default_mode);
    while modes.len() < steps {
        modes.push(last_mode);
    }
    modes.truncate(steps);
    modes
        .into_iter()
        .map(|code| duty_mode_name(code).unwrap_or("Camp").to_owned())
        .collect()
}

/// Deterministic linear fallback when the Chronos-2 gRPC server is unreachable
/// (e.g. Windows native without UDS or ML service offline).
#[must_use]
pub fn linear_battery_fallback(req: &BatteryRequest, notice: Option<String>) -> BatteryForecastResult {
    let mut ordered = req.history.clone();
    ordered.sort_by_key(|pt| pt.t_unix);

    let last = ordered.last().cloned().unwrap_or(BatteryPoint {
        t_unix: 0,
        level_pct: 50.0,
        duty_mode: DutyMode::Camp as i32,
        temp_c: None,
        rssi_dbm: None,
    });
    let last_soc = last.level_pct.clamp(0.0, 100.0);
    let horizon_minutes = if req.horizon_minutes <= 0 {
        DEFAULT_HORIZON_MINUTES
    } else {
        req.horizon_minutes.clamp(STEP_MINUTES, MAX_HORIZON_MINUTES)
    };
    let steps = usize::try_from((horizon_minutes + STEP_MINUTES - 1) / STEP_MINUTES)
        .unwrap_or(48)
        .clamp(1, 192);
    let planned_labels = normalize_planned_labels(req, steps, last.duty_mode);

    let mut p10 = Vec::with_capacity(steps);
    let mut p50 = Vec::with_capacity(steps);
    let mut p90 = Vec::with_capacity(steps);
    let (mut cur10, mut cur50, mut cur90) = (last_soc, last_soc, last_soc);

    for label in &planned_labels {
        let mode = parse_duty_mode(label).unwrap_or(DutyMode::Camp);
        let rate = fallback_drain_per_step(mode);
        cur10 = (cur10 - rate * 1.25).clamp(0.0, last_soc);
        cur50 = (cur50 - rate).clamp(0.0, last_soc);
        cur90 = (cur90 - rate * 0.75).clamp(0.0, last_soc);
        p10.push(cur10);
        p50.push(cur50);
        p90.push(cur90);
    }

    let eta10 = compute_eta_unix(&p10, last_soc, last.t_unix, STEP_MINUTES);
    let eta50 = compute_eta_unix(&p50, last_soc, last.t_unix, STEP_MINUTES);
    let eta90 = compute_eta_unix(&p90, last_soc, last.t_unix, STEP_MINUTES);

    BatteryForecastResult {
        trip_id: req.trip_id.clone(),
        model: "linear-fallback".to_owned(),
        fallback: true,
        ml_available: false,
        step_minutes: STEP_MINUTES,
        horizon_minutes: i32::try_from(steps).unwrap_or(48) * STEP_MINUTES,
        last_t_unix: last.t_unix,
        last_soc_pct: last_soc,
        planned_duty_modes: planned_labels,
        p10,
        p50,
        p90,
        empty_eta_unix_p10: eta10,
        empty_eta_unix_p50: eta50,
        empty_eta_unix_p90: eta90,
        notice,
    }
}

fn from_proto_forecast(req: &BatteryRequest, reply: BatteryForecast) -> BatteryForecastResult {
    let last = req.history.iter().max_by_key(|pt| pt.t_unix);
    let last_t_unix = last.map_or(0, |pt| pt.t_unix);
    let last_soc_pct = last.map_or(0.0, |pt| pt.level_pct.clamp(0.0, 100.0));
    let default_mode = last.map_or(DutyMode::Camp as i32, |pt| pt.duty_mode);
    let step_minutes = if reply.step_minutes > 0 {
        reply.step_minutes
    } else {
        STEP_MINUTES
    };
    let steps = reply.p50.len().max(1);
    let planned_duty_modes = normalize_planned_labels(req, steps, default_mode);

    BatteryForecastResult {
        trip_id: req.trip_id.clone(),
        model: reply.model,
        fallback: false,
        ml_available: true,
        step_minutes,
        horizon_minutes: i32::try_from(steps).unwrap_or(48) * step_minutes,
        last_t_unix,
        last_soc_pct,
        planned_duty_modes,
        p10: reply.p10,
        p50: reply.p50,
        p90: reply.p90,
        empty_eta_unix_p10: reply.empty_eta_unix_p10.filter(|&v| v > 0),
        empty_eta_unix_p50: (reply.empty_eta_unix_p50 > 0).then_some(reply.empty_eta_unix_p50),
        empty_eta_unix_p90: reply.empty_eta_unix_p90.filter(|&v| v > 0),
        notice: None,
    }
}

/// Calls `gfc-rpc` `ForecastBattery`, falling back cleanly to deterministic
/// rules if the ML server is disabled, unreachable, or returns an error.
pub async fn forecast_battery_or_fallback(gateway: &MlGateway, req: BatteryRequest) -> BatteryForecastResult {
    if !gateway.enabled {
        return linear_battery_fallback(
            &req,
            Some("Layanan ML dinonaktifkan; menampilkan estimasi aturan linier.".to_owned()),
        );
    }

    let rpc_fut = async {
        let mut client = gfc_rpc::connect(&gateway.socket)
            .await
            .map_err(|err| format!("koneksi ML gagal: {err}"))?;
        let response = client
            .forecast_battery(req.clone())
            .await
            .map_err(|err| format!("RPC ForecastBattery gagal: {}", err.message()))?;
        Ok::<BatteryForecast, String>(response.into_inner())
    };

    match tokio::time::timeout(gateway.timeout, rpc_fut).await {
        Ok(Ok(reply)) => from_proto_forecast(&req, reply),
        Ok(Err(reason)) => {
            tracing::warn!(reason = %reason, "ML battery service unavailable; using linear fallback");
            linear_battery_fallback(
                &req,
                Some("Estimasi ML tidak tersedia; menampilkan aturan linier sederhana.".to_owned()),
            )
        }
        Err(_) => {
            tracing::warn!("ML battery RPC timed out; using linear fallback");
            linear_battery_fallback(
                &req,
                Some("Estimasi ML melebihi batas waktu; menampilkan aturan linier sederhana.".to_owned()),
            )
        }
    }
}

/// Queries `gfc-rpc` `Health` without failing HTTP requests when the ML service is down.
pub async fn ml_health_status(gateway: &MlGateway) -> MlHealthStatus {
    if !gateway.enabled {
        return MlHealthStatus {
            available: false,
            status: "DISABLED".to_owned(),
            models: Vec::new(),
            socket: gateway.socket.clone(),
            error: Some("GFC_ML_ENABLED=false".to_owned()),
        };
    }

    let rpc_fut = async {
        let mut client = gfc_rpc::connect(&gateway.socket).await.map_err(|err| err.to_string())?;
        let resp = client
            .health(HealthRequest {})
            .await
            .map_err(|err| err.message().to_owned())?;
        Ok::<_, String>(resp.into_inner())
    };

    match tokio::time::timeout(gateway.timeout, rpc_fut).await {
        Ok(Ok(health)) => MlHealthStatus {
            available: true,
            status: health.status,
            models: health.models,
            socket: gateway.socket.clone(),
            error: None,
        },
        Ok(Err(err)) => MlHealthStatus {
            available: false,
            status: "UNAVAILABLE".to_owned(),
            models: Vec::new(),
            socket: gateway.socket.clone(),
            error: Some(err),
        },
        Err(_) => MlHealthStatus {
            available: false,
            status: "TIMEOUT".to_owned(),
            models: Vec::new(),
            socket: gateway.socket.clone(),
            error: Some("health check timed out".to_owned()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observation_status_bits_map_to_battery_point() {
        // battery_level = 1 (14%), moving = 1 -> Cadangan (low battery overrides moving)
        let low = observation_to_battery_point(1_796_860_800, -78, (1 << 5) | 1);
        assert_eq!(low.level_pct, 14.0);
        assert_eq!(low.duty_mode, DutyMode::Cadangan as i32);
        assert_eq!(low.rssi_dbm, Some(-78.0));

        // battery_level = 6 (86%), sos = 1 -> Siaga
        let sos = observation_to_battery_point(1_796_860_800, -70, (1 << 6) | 6);
        assert_eq!(sos.level_pct, 86.0);
        assert_eq!(sos.duty_mode, DutyMode::Siaga as i32);

        // battery_level = 6 (86%), moving = 1 -> Trek
        let trek = observation_to_battery_point(1_796_860_800, -72, (1 << 5) | 6);
        assert_eq!(trek.duty_mode, DutyMode::Trek as i32);
    }

    #[test]
    fn fallback_shifts_counterfactually_between_cadangan_and_burst() {
        let history = vec![BatteryPoint {
            t_unix: 1_796_860_800,
            level_pct: 40.0,
            duty_mode: DutyMode::Trek as i32,
            temp_c: None,
            rssi_dbm: None,
        }];
        let req_cadangan = BatteryRequest {
            trip_id: "trip-t6".into(),
            history: history.clone(),
            planned_duty_modes: vec![DutyMode::Cadangan as i32],
            horizon_minutes: 720,
        };
        let req_burst = BatteryRequest {
            trip_id: "trip-t6".into(),
            history,
            planned_duty_modes: vec![DutyMode::Burst as i32],
            horizon_minutes: 720,
        };

        let cadangan = linear_battery_fallback(&req_cadangan, None);
        let burst = linear_battery_fallback(&req_burst, None);

        assert!(cadangan.fallback);
        assert_eq!(cadangan.p50.len(), 48);
        assert!(cadangan.p50.last() > burst.p50.last());
        assert!(burst.empty_eta_unix_p50.is_some());
    }
}
