use laravel::config::database::{ConnectionConfig, Database};
use laravel::config::{self, Env};

#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database::from_env(env);
    let url = std::env::var("DATABASE_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "postgres://postgres:postgres@127.0.0.1/laravel".to_owned());

    database
        .add_connection("postgres", ConnectionConfig::new(url))
        .apply_env(env);

    database
}
