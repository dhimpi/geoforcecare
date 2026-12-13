use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "true"),
            ("GFC_MAGMA_LIVE", "false"),
            ("GFC_ML_SOCKET", "/tmp/gfc-ml-test-disabled.sock"),
            ("GFC_ML_TIMEOUT_MS", "200"),
            ("GFC_ADMIN_TOKEN", "test-admin-token"),
            (
                "GFC_ROOT_SEED",
                "1111111111111111111111111111111111111111111111111111111111111111",
            ),
            (
                "GFC_REGION_SEED",
                "2222222222222222222222222222222222222222222222222222222222222222",
            ),
            (
                "GFC_RECEIPT_SEED",
                "3333333333333333333333333333333333333333333333333333333333333333",
            ),
            ("BCRYPT_ROUNDS", "4"),
            ("BROADCAST_CONNECTION", "discard"),
            ("CACHE_STORE", "memory"),
            ("FEATURE_STORE", "memory"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("OTEL_SDK_DISABLED", "true"),
            ("QUEUE_CONNECTION", "sync"),
            ("SEARCH_ENGINE", "database"),
            ("SESSION_DRIVER", "memory"),
            ("SMS_SENDER", "log"),
            ("WORKFLOW_STORE", "memory"),
        ])
        // Each test borrows an isolated, migrated database slot that rolls back when
        // it finishes, so tests never share the dev database and need no manual
        // TRUNCATE cleanup.
        .refresh_database()
}
