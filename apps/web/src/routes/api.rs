use laravel::prelude::*;
use serde_json::json;

use crate::http::handlers::gfc;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));
    route.get("/v1/gfc/status", gfc::status);
    route.post("/v1/gfc/booking/check", gfc::check_booking);
    route.post("/v1/gfc/headcount", gfc::sample_headcount);
    route.post("/v1/gfc/trips/register", gfc::register_trip);
    route.post("/v1/gfc/bundles", gfc::ingest_bundle);
    route.post("/v1/gfc/ews/reassemble", gfc::reassemble_ews);
    route.post("/v1/gfc/alerts/issue", gfc::issue_alert);
    route.post("/v1/gfc/alerts/verify", gfc::verify_alert);
    route.get("/v1/gfc/alerts/active", gfc::active_alerts);
}
