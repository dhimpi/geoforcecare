use laravel::prelude::*;

use crate::http::handlers::{pages, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    // Presentation routes for the GFC console. They only read data the backend
    // already keeps; no API contract changes.
    route.get("/live", pages::live);
    route.get("/posko", pages::posko);
    route.get("/booking", pages::booking);
    route.get("/audit", pages::audit);
    route.get("/evaluasi", pages::evaluasi);
    route.get("/simulasi", pages::simulasi);

    route.fallback(async || laravel::abort(404));
}
