use gfc_magma::MagmaHub;
use laravel::foundation::ApplicationBuilder;
use laravel::{Application, inertia, model};

use crate::http::middleware::{HandleInertiaRequests, example_middleware};
use crate::models::User;
use crate::routes;

laravel::db::migrations!(fn migrations = "database/migrations");

/// The application without the boot-time MAGMA poller: for tests, `migrate`, and
/// every other console command. The poller is still built on demand the first
/// time a handler injects it.
pub fn configure() -> ApplicationBuilder {
    configure_with(false)
}

/// The application for this process's command line: the MAGMA poller starts at
/// boot only when `run` will serve HTTP, so `migrate`, other commands, and
/// scheduled tasks never start a second poller beside the server on the same
/// App ID quota (review #12, ADR-0004 assumes one poller).
pub fn configure_for_args(arguments: impl IntoIterator<Item = std::ffi::OsString>) -> ApplicationBuilder {
    configure_with(serves_http(arguments))
}

/// Whether `run` serves HTTP for these arguments (the program name excluded):
/// no arguments at all, or `serve` first. Anything else counts as a console
/// command, including option-only forms such as `--port 8080` that Laravel would
/// also serve; there the poller merely starts on first use instead of at boot,
/// which is the safe side.
pub fn serves_http(arguments: impl IntoIterator<Item = std::ffi::OsString>) -> bool {
    match arguments.into_iter().next() {
        None => true,
        Some(first) => first == "serve",
    }
}

fn configure_with(start_magma_poller: bool) -> ApplicationBuilder {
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
            // Behind a reverse proxy (deploy/compose.yml with Caddy), trust only
            // the proxy addresses listed in GFC_TRUSTED_PROXIES, so per-IP rate
            // limits see the client and not the proxy. Unset means trust none.
            let proxies = trusted_proxies(std::env::var("GFC_TRUSTED_PROXIES").ok().as_deref());
            if !proxies.is_empty() {
                middleware.trust_proxies(proxies);
            }
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests))
                    .append(example_middleware);
            });
        })
        .booted(async move |app| {
            // Resolve trust anchors at boot so missing seeds, the admin token, or
            // the database URL stop the server instead of surfacing on the first
            // request. The error names the variable only and never its value.
            app.resolve::<crate::config::services::TrustAnchors>().await?;

            // When serving HTTP, polling starts at boot rather than at the first
            // request that asks for MAGMA data, so change detection runs from the
            // start. Console commands skip it (see `configure_for_args`).
            if start_magma_poller {
                app.resolve::<MagmaHub>().await?;
            }

            Ok(())
        })
}

/// Comma-separated IPs or CIDR networks; blanks are ignored. `*` is refused
/// here on purpose: the deployment names its proxy explicitly.
fn trusted_proxies(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && *entry != "*")
        .map(str::to_owned)
        .collect()
}

pub fn create() -> Application {
    configure().create()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::{serves_http, trusted_proxies};

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn only_the_server_starts_the_magma_poller_at_boot() {
        assert!(serves_http(args(&[])));
        assert!(serves_http(args(&["serve"])));
        assert!(serves_http(args(&["serve", "--port", "8080"])));
        assert!(!serves_http(args(&["migrate", "--force"])));
        assert!(!serves_http(args(&["schedule:work"])));
        assert!(!serves_http(args(&["gfc:operator:create"])));
        assert!(!serves_http(args(&["--help"])));
        assert!(!serves_http(args(&["--version"])));
    }

    #[test]
    fn trusted_proxies_are_explicit_and_never_a_wildcard() {
        assert!(trusted_proxies(None).is_empty());
        assert!(trusted_proxies(Some("  ")).is_empty());
        assert!(trusted_proxies(Some("*")).is_empty());
        assert_eq!(
            trusted_proxies(Some(" 172.31.250.10 , ,10.0.0.0/8,*")),
            vec!["172.31.250.10".to_owned(), "10.0.0.0/8".to_owned()]
        );
    }
}
