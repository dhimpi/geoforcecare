//! Startup fail-fast checks.
//!
//! Outside `APP_ENV=testing` the server must refuse to boot when a critical
//! secret or the database URL is missing. The failure message must name the
//! variable without ever echoing its value, and there is no fallback to the
//! testing seeds. These tests build an application from an isolated (empty)
//! environment directory so the process/CI environment cannot supply secrets
//! by accident.

const SEED_ROOT: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SEED_REGION: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const SEED_RECEIPT: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const ADMIN_TOKEN: &str = "startup-admin-token-should-never-print";
const DUMMY_DATABASE_URL: &str = "postgres://startup:startup@127.0.0.1:5432/startup";

// Distinct, non-test values that a real deployment could use.
const PROD_ROOT_SEED: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PROD_REGION_SEED: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const PROD_RECEIPT_SEED: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const PROD_ADMIN_TOKEN: &str = "production-operator-token";

fn configure_with(envs: Vec<(&'static str, &'static str)>) -> laravel::Application {
    // `Env::from_iter` deliberately excludes the process environment, so a
    // `DATABASE_URL` or secret set in CI cannot make a "missing" case pass.
    let env = laravel::config::Env::from_iter(envs);
    app::configure().replace_env(env).create()
}

/// Boots the app and returns the failure message. Panics if startup succeeds.
async fn boot_error(envs: Vec<(&'static str, &'static str)>) -> String {
    let application = configure_with(envs);
    application
        .boot()
        .await
        .expect_err("startup must fail without required configuration")
        .to_string()
}

fn seeds() -> [(&'static str, &'static str); 3] {
    [
        ("GFC_ROOT_SEED", SEED_ROOT),
        ("GFC_REGION_SEED", SEED_REGION),
        ("GFC_RECEIPT_SEED", SEED_RECEIPT),
    ]
}

/// Distinct, non-test seeds (accepted outside testing).
fn production_seeds() -> [(&'static str, &'static str); 3] {
    [
        ("GFC_ROOT_SEED", PROD_ROOT_SEED),
        ("GFC_REGION_SEED", PROD_REGION_SEED),
        ("GFC_RECEIPT_SEED", PROD_RECEIPT_SEED),
    ]
}

fn assert_no_secret_leak(message: &str) {
    for secret in [SEED_ROOT, SEED_REGION, SEED_RECEIPT, ADMIN_TOKEN] {
        assert!(
            !message.contains(secret),
            "startup error leaked a secret value: {message}"
        );
    }
}

#[tokio::test]
async fn production_startup_rejects_missing_admin_token() {
    let mut envs = vec![("APP_ENV", "production"), ("DATABASE_URL", DUMMY_DATABASE_URL)];
    envs.extend(production_seeds());

    let message = boot_error(envs).await;
    assert!(message.contains("GFC_ADMIN_TOKEN"), "{message}");
    assert_no_secret_leak(&message);
}

#[tokio::test]
async fn production_startup_rejects_missing_database_url() {
    let mut envs = vec![("APP_ENV", "production"), ("GFC_ADMIN_TOKEN", ADMIN_TOKEN)];
    envs.extend(production_seeds());

    let message = boot_error(envs).await;
    assert!(message.contains("DATABASE_URL"), "{message}");
    assert_no_secret_leak(&message);
}

#[tokio::test]
async fn production_startup_rejects_each_missing_seed_without_test_fallback() {
    // Drop one seed at a time while keeping the other required values present.
    for missing in ["GFC_ROOT_SEED", "GFC_REGION_SEED", "GFC_RECEIPT_SEED"] {
        let mut envs = vec![
            ("APP_ENV", "production"),
            ("GFC_ADMIN_TOKEN", ADMIN_TOKEN),
            ("DATABASE_URL", DUMMY_DATABASE_URL),
        ];
        for (name, value) in production_seeds() {
            if name != missing {
                envs.push((name, value));
            }
        }

        let message = boot_error(envs).await;
        assert!(message.contains(missing), "{missing}: {message}");
        assert_no_secret_leak(&message);
    }
}

#[tokio::test]
async fn production_startup_rejects_known_test_seeds() {
    // Each repository test seed is refused outside APP_ENV=testing, even when
    // every other required value is present.
    for (name, test_seed) in [
        ("GFC_ROOT_SEED", SEED_ROOT),
        ("GFC_REGION_SEED", SEED_REGION),
        ("GFC_RECEIPT_SEED", SEED_RECEIPT),
    ] {
        let mut envs = vec![
            ("APP_ENV", "production"),
            ("GFC_ADMIN_TOKEN", PROD_ADMIN_TOKEN),
            ("DATABASE_URL", DUMMY_DATABASE_URL),
            ("GFC_ROOT_SEED", PROD_ROOT_SEED),
            ("GFC_REGION_SEED", PROD_REGION_SEED),
            ("GFC_RECEIPT_SEED", PROD_RECEIPT_SEED),
        ];
        // Later entries win, so this overrides the production seed for `name`.
        envs.push((name, test_seed));

        let message = boot_error(envs).await;
        assert!(message.contains(name), "{name}: {message}");
        assert!(!message.contains(test_seed), "leaked test seed: {message}");
    }
}

#[tokio::test]
async fn production_startup_rejects_known_test_admin_tokens() {
    for token in ["test-admin-token", "ci-test-admin-token"] {
        let mut envs = vec![
            ("APP_ENV", "production"),
            ("DATABASE_URL", DUMMY_DATABASE_URL),
            ("GFC_ROOT_SEED", PROD_ROOT_SEED),
            ("GFC_REGION_SEED", PROD_REGION_SEED),
            ("GFC_RECEIPT_SEED", PROD_RECEIPT_SEED),
        ];
        envs.push(("GFC_ADMIN_TOKEN", token));

        let message = boot_error(envs).await;
        assert!(message.contains("GFC_ADMIN_TOKEN"), "{token}: {message}");
        assert!(!message.contains(token), "leaked test token: {message}");
    }
}

#[tokio::test]
async fn production_startup_accepts_distinct_operator_values() {
    // Guards against over-rejection: values that are not the known test values
    // are accepted and the application boots.
    let envs = vec![
        ("APP_ENV", "production"),
        ("DATABASE_URL", DUMMY_DATABASE_URL),
        ("GFC_ROOT_SEED", PROD_ROOT_SEED),
        ("GFC_REGION_SEED", PROD_REGION_SEED),
        ("GFC_RECEIPT_SEED", PROD_RECEIPT_SEED),
        ("GFC_ADMIN_TOKEN", PROD_ADMIN_TOKEN),
    ];

    configure_with(envs)
        .boot()
        .await
        .expect("distinct operator values must boot outside testing");
}

#[tokio::test]
async fn testing_environment_does_not_require_production_secrets() {
    // `for_testing` sets APP_ENV=testing; only the seeds (used by every request)
    // are provided. Admin token and DATABASE_URL must not be required here.
    let mut envs = vec![("APP_ENV", "testing")];
    envs.extend(seeds());

    configure_with(envs)
        .boot()
        .await
        .expect("testing environment may omit admin token and database url");
}
