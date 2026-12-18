//! The main server's check-in (D14, AC-8 of AZ-4520): every minute, the whole site's alarms to this machine's
//! check-in address. Scheduled only when the address is set (AC-2 of AZ-4521: no new janitor without it).

use std::sync::Arc;
use std::time::Duration;

use contracts::{CheckInOutcome, CycleStats, Janitor, JanitorError, async_trait};
use sc_clock::Timestamp;
use sc_observability::log_warn;

use super::board::MainStatusBoard;
use super::check_in::CheckInMessage;
use super::sender::CheckIn;

/// How long reading the site's status may take; past it the check-in says the status is unknown (AC-9).
const READ_LIMIT: Duration = Duration::from_secs(20);

pub struct MainCheckIn {
    board: Arc<MainStatusBoard>,
    check_in: CheckIn,
}

impl MainCheckIn {
    pub fn new(board: Arc<MainStatusBoard>, check_in: CheckIn) -> Self {
        MainCheckIn { board, check_in }
    }
}

#[async_trait]
impl Janitor for MainCheckIn {
    fn name(&self) -> &'static str {
        "check_in"
    }

    async fn run_cycle(&self, _now: Timestamp) -> Result<CycleStats, JanitorError> {
        let items = match tokio::time::timeout(READ_LIMIT, self.board.status()).await {
            Ok(Ok(items)) => Some(items),
            Ok(Err(error)) => {
                log_warn!(
                    "site status not read for the check-in",
                    err_code = "status_unknown",
                    err = &error
                );
                None
            }
            Err(_) => {
                log_warn!(
                    "site status not read in time for the check-in",
                    err_code = "status_unknown"
                );
                None
            }
        };
        let message = CheckInMessage::from_site(items.as_deref());
        let sent = self.check_in.send(&message).await == CheckInOutcome::Sent;
        Ok(CycleStats {
            processed: u64::from(sent),
        })
    }
}
