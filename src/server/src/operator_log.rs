//! What the operator did from the command line, in the activity log (AZ-4844): one `admin_action` without an actor,
//! written after a command changed something. Ids, codes and counts only.

use contracts::async_trait;
use sc_audit::{AuditDetail, AuditError, AuditEvent, AuditEventKind, AuditWriter, SubjectRef};
use sc_observability::log_error;
use uuid::Uuid;

use crate::context::ServiceContext;

/// Where an operator's action is written; a port, so the command tests need no database.
#[async_trait]
pub trait OperatorLog: Send + Sync {
    async fn write(&self, event: AuditEvent) -> Result<(), AuditError>;
}

#[async_trait]
impl OperatorLog for AuditWriter {
    async fn write(&self, event: AuditEvent) -> Result<(), AuditError> {
        self.record(event).await
    }
}

/// Records `action` on `account`, when it was one person's. The change is made already, so a failure is logged and
/// `false`: the command still says what it did ([`Outcome::recorded`]).
#[must_use]
pub(crate) async fn record(
    services: &ServiceContext,
    action: &'static str,
    account: Option<Uuid>,
    count: Option<u64>,
) -> bool {
    let detail = AuditDetail::new().with_code("action", action);
    let event = AuditEvent {
        subject: account.map(|id| SubjectRef {
            subject_type: "account",
            id,
        }),
        detail: match count {
            Some(count) => detail.with_int("count", i64::try_from(count).unwrap_or(i64::MAX)),
            None => detail,
        },
        ..AuditEvent::new(AuditEventKind::AdminAction)
    };
    let log = match services.get::<dyn OperatorLog>().await {
        Ok(log) => log,
        Err(error) => {
            log_error!("operator action not recorded", err = &error);
            return false;
        }
    };
    match log.write(event).await {
        Ok(()) => true,
        Err(error) => {
            log_error!("operator action not recorded", err = &error);
            false
        }
    }
}
