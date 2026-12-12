use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::{gfc, live_status};

/// Largest observation bundle accepted (CLAUDE.md §7.3, 256 KB).
const MAX_BUNDLE_BYTES: usize = 256 * 1024;

/// Body cap for small JSON requests (activation, registration, admin calls).
const MAX_SMALL_JSON_BYTES: usize = 16 * 1024;
/// Body cap for route checks, fragment sets and signed alerts.
const MAX_JSON_BYTES: usize = 64 * 1024;

/// Every route is throttled per client IP (CLAUDE.md §7.3). Equal throttles
/// share one count unless they name a bucket, so each group gets its own.
pub fn routes(route: &mut Router) {
    route
        .get("/version", async || Json(json!({ "laravel": laravel::VERSION })))
        .middleware(Throttle::per_minute(60).bucket("status"));
    route
        .get("/v1/gfc/status", gfc::status)
        .middleware(Throttle::per_minute(60).bucket("status"));
    route
        .post("/v1/gfc/booking/check", gfc::check_booking)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(120));
    route
        .post("/v1/gfc/headcount", gfc::sample_headcount)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(120));
    route
        .post("/v1/gfc/trips/register", gfc::register_trip)
        .middleware(LimitBody::bytes(MAX_SMALL_JSON_BYTES))
        .middleware(Throttle::per_minute(60));
    route
        .post("/v1/gfc/bundles", gfc::ingest_bundle)
        .middleware(LimitBody::bytes(MAX_BUNDLE_BYTES))
        .middleware(Throttle::per_minute(120));
    route
        .post("/v1/gfc/ews/reassemble", gfc::reassemble_ews)
        .middleware(LimitBody::bytes(MAX_SMALL_JSON_BYTES))
        .middleware(Throttle::per_minute(60).bucket("public-tools"));
    route
        .post("/v1/gfc/alerts/issue", gfc::issue_alert)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(30).bucket("admin"));
    route
        .post("/v1/gfc/alerts/verify", gfc::verify_alert)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(60).bucket("public-tools"));
    route
        .get("/v1/gfc/alerts/active", gfc::active_alerts)
        .middleware(Throttle::per_minute(120).bucket("alerts-read"));
    route
        .get("/v1/gfc/alerts/{id}/fragments", gfc::alert_fragments)
        .middleware(Throttle::per_minute(120).bucket("alerts-read"));
    route
        .post("/v1/gfc/devices/activate", gfc::activate_device)
        .middleware(LimitBody::bytes(MAX_SMALL_JSON_BYTES))
        .middleware(Throttle::per_minute(30).bucket("activation"));
    route
        .get("/v1/gfc/sync", gfc::sync)
        .middleware(Throttle::per_minute(120));
    route
        .get("/v1/gfc/live/status", live_status::index)
        .middleware(Throttle::per_minute(120).bucket("live"));
    // The full log is read and its tree head signed on every call (finding #11),
    // so this route gets the tightest public limit.
    route
        .get("/v1/gfc/audit/log", gfc::audit_log)
        .middleware(Throttle::per_minute(30).bucket("audit"));
    route
        .post("/v1/gfc/revocations/publish", gfc::publish_revocation)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(30).bucket("admin"));
    route
        .get("/v1/gfc/ml/health", gfc::ml_health)
        .middleware(Throttle::per_minute(60).bucket("ml"));
    // Up to 512 history points (checked in the handler) stay well under 64 KB.
    // Each call may run a 120M-parameter model on the server CPU, so besides the
    // per-client limit every client together shares one ceiling.
    route
        .post("/v1/gfc/battery/forecast", gfc::forecast_battery)
        .middleware(LimitBody::bytes(MAX_JSON_BYTES))
        .middleware(Throttle::per_minute(20).bucket("ml-forecast"))
        .middleware(Throttle::per_minute(120).global().bucket("ml-forecast-all"));
}
