use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    // Read `DATABASE_URL` from the config env so tests pick up `.env` / `.env.testing`
    // rather than only the process environment.
    let url: String = env
        .get::<String>("DATABASE_URL")
        .or_else(|| std::env::var("DATABASE_URL").ok())
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "postgres://postgres:postgres@127.0.0.1/laravel".to_owned());

    // Local PostgreSQL (docker compose) has no TLS. When neither the URL nor
    // `PGSSLMODE` says otherwise, default to `sslmode=disable` so the driver does
    // not attempt TLS (which fails with "os error 10054" against the local proxy).
    let url = if url.contains("sslmode=") || std::env::var_os("PGSSLMODE").is_some() {
        url
    } else {
        format!("{url}{}sslmode=disable", if url.contains('?') { '&' } else { '?' })
    };

    database
        .add_connection("postgres", ConnectionConfig::new(url))
        .apply_env(env);

    database
}
