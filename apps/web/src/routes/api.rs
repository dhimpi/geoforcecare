use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{gfc, live_status};

/// Largest observation bundle accepted (CLAUDE.md §7.3, 256 KB).
const MAX_BUNDLE_BYTES: usize = 256 * 1024;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/v1/gfc/status", gfc::status);
    route
        .post("/v1/gfc/booking/check", gfc::check_booking)
        .middleware(Throttle::per_minute(120));
    route
        .post("/v1/gfc/headcount", gfc::sample_headcount)
        .middleware(Throttle::per_minute(120));
    route
        .post("/v1/gfc/trips/register", gfc::register_trip)
        .middleware(Throttle::per_minute(60));
    route
        .post("/v1/gfc/bundles", gfc::ingest_bundle)
        .middleware(LimitBody::bytes(MAX_BUNDLE_BYTES))
        .middleware(Throttle::per_minute(120));
    route.post("/v1/gfc/ews/reassemble", gfc::reassemble_ews);
    route.post("/v1/gfc/alerts/issue", gfc::issue_alert);
    route.post("/v1/gfc/alerts/verify", gfc::verify_alert);
    route.get("/v1/gfc/alerts/active", gfc::active_alerts);
    route.get("/v1/gfc/alerts/{id}/fragments", gfc::alert_fragments);
    route.post("/v1/gfc/devices/activate", gfc::activate_device);
    route
        .get("/v1/gfc/sync", gfc::sync)
        .middleware(Throttle::per_minute(120));
    route.get("/v1/gfc/live/status", live_status::index);
    route.get("/v1/gfc/audit/log", gfc::audit_log);
    route.post("/v1/gfc/revocations/publish", gfc::publish_revocation);
    route.get("/v1/gfc/ml/health", gfc::ml_health);
    route
        .post("/v1/gfc/battery/forecast", gfc::forecast_battery)
        .middleware(Throttle::per_minute(120));
}
