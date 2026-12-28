use std::sync::Arc;

use serde::Serialize;

use crate::error::ApplicationError;
use crate::ports::{DatabaseHealthPort, DatabaseReadiness};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemHealthReport {
    pub status: &'static str,
    pub service: &'static str,
    pub version: &'static str,
    pub database: DatabaseReadiness,
}

pub struct CheckSystemHealthUseCase {
    db_health: Arc<dyn DatabaseHealthPort>,
}

impl CheckSystemHealthUseCase {
    #[must_use]
    pub fn new(db_health: Arc<dyn DatabaseHealthPort>) -> Self {
        Self { db_health }
    }

    pub async fn execute(&self) -> Result<SystemHealthReport, ApplicationError> {
        let database = self.db_health.check_readiness().await?;
        if !database.connected {
            return Err(ApplicationError::DatabaseUnavailable(
                "database health probe reported disconnected".to_owned(),
            ));
        }

        Ok(SystemHealthReport {
            status: "ok",
            service: "lavora-api",
            version: env!("CARGO_PKG_VERSION"),
            database,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::error::ApplicationError;
    use crate::ports::{BoxFuture, DatabaseHealthPort, DatabaseReadiness};

    use super::CheckSystemHealthUseCase;

    struct StubHealthPort {
        healthy: bool,
    }

    impl DatabaseHealthPort for StubHealthPort {
        fn check_readiness(&self) -> BoxFuture<'_, Result<DatabaseReadiness, ApplicationError>> {
            let healthy = self.healthy;
            Box::pin(async move {
                if healthy {
                    Ok(DatabaseReadiness {
                        connected: true,
                        applied_migrations: 1,
                    })
                } else {
                    Err(ApplicationError::DatabaseUnavailable(
                        "connection refused".to_owned(),
                    ))
                }
            })
        }
    }

    #[tokio::test]
    async fn returns_ok_report_when_database_is_ready() -> Result<(), Box<dyn std::error::Error>> {
        let use_case = CheckSystemHealthUseCase::new(Arc::new(StubHealthPort { healthy: true }));
        let report = use_case.execute().await?;

        assert_eq!(report.status, "ok");
        assert_eq!(report.service, "lavora-api");
        assert!(report.database.connected);
        assert_eq!(report.database.applied_migrations, 1);
        Ok(())
    }

    #[tokio::test]
    async fn propagates_database_unavailable_when_probe_fails() {
        let use_case = CheckSystemHealthUseCase::new(Arc::new(StubHealthPort { healthy: false }));
        let result = use_case.execute().await;

        assert!(matches!(
            result,
            Err(ApplicationError::DatabaseUnavailable(_))
        ));
    }
}
