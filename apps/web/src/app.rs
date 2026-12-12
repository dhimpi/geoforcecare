use gfc_magma::MagmaHub;
use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
        .booted(async |app| {
            // Resolve trust anchors at boot so missing seeds, the admin token, or
            // the database URL stop the server instead of surfacing on the first
            // request. The error names the variable only and never its value.
            app.resolve::<crate::config::services::TrustAnchors>().await?;

            // Polling starts at boot, not at the first request that asks for MAGMA data...
            app.resolve::<MagmaHub>().await?;

            Ok(())
        })
}

pub fn create() -> Application {
    configure().create()
}
