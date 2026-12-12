use std::time::Duration;

use sqlx::PgPool;
use sqlx::migrate::MigrateError;
use sqlx::postgres::PgPoolOptions;

/// Connection pool to the service's PostgreSQL database.
/// Schema changes only via `migrations/` (`just db-migration-add`), applied by [`Database::migrate`]:
/// the explicit `migrate` command (`just db-migrate`, a deployment step) and the tests. The service
/// never migrates on startup.
#[derive(Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// Pool that connects on first use: the process starts (and answers `/healthz/live`) without a
    /// database; `/healthz/ready` reports whether the database answers.
    pub fn connect_lazy(url: &str) -> Result<Self, sqlx::Error> {
        Ok(Self {
            pool: Self::options().connect_lazy(url)?,
        })
    }

    pub async fn connect(url: &str) -> Result<Self, sqlx::Error> {
        Ok(Self {
            pool: Self::options().connect(url).await?,
        })
    }

    /// Applies pending migrations from `migrations/` (embedded at compile time).
    pub async fn migrate(&self) -> Result<(), MigrateError> {
        sqlx::migrate!("../../migrations").run(&self.pool).await
    }

    /// Readiness probe: true when a trivial query succeeds.
    pub async fn ping(&self) -> bool {
        sqlx::query_scalar!("SELECT 1 AS ok")
            .fetch_one(&self.pool)
            .await
            .is_ok()
    }

    /// Raw pool for adapters in this crate and for integration tests that inspect tables.
    #[must_use]
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    fn options() -> PgPoolOptions {
        PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
    }
}
