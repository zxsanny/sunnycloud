//! Whether the system lets the daemon into the root of a pair (the privacy controls of macOS, 14 §5). Only opening
//! the folder tells: in a refused one `lstat` still answers, a missing name is just not found, and a new file can
//! even be made.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sc_clock::Clock;
use tokio::sync::watch;

use crate::platform_fs::PlatformFs;

pub(super) struct AccessProbe {
    pub root: PathBuf,
    pub every: Duration,
    /// True while the system refuses the root.
    pub refused: Arc<watch::Sender<bool>>,
}

/// Looks until the pair stops; `changes` is told when the answer is another one. Returns at once without a probe.
pub(super) async fn watch_access<F: PlatformFs + 'static>(
    fs: Arc<F>,
    probe: Option<AccessProbe>,
    clock: Arc<dyn Clock>,
    changes: watch::Sender<()>,
) {
    let Some(probe) = probe else {
        return;
    };
    loop {
        let (fs, root) = (Arc::clone(&fs), probe.root.clone());
        // An unanswered question of the system holds the call, so a pair has only one at a time.
        match tokio::task::spawn_blocking(move || fs.open_root(&root).map(drop)).await {
            Ok(answer) => {
                let refused = answer.is_err_and(|error| error.is_permission_denied());
                let is_news = probe
                    .refused
                    .send_if_modified(|known| std::mem::replace(known, refused) != refused);
                if is_news {
                    tracing::warn!(
                        refused,
                        "the system's answer for a folder of a pair changed"
                    );
                    changes.send_replace(());
                }
            }
            Err(error) => tracing::error!(%error, "the access to a folder is not known"),
        }
        let now = clock.monotonic();
        let next = now.checked_add(probe.every).unwrap_or(now);
        if clock.sleep_until_monotonic(next).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use sc_clock::{ManualClock, Timestamp};
    use tokio::time::timeout;

    use super::*;
    use crate::platform_fs::fake::FakeFs;

    const PERIOD: Duration = Duration::from_secs(5);
    const SOON: Duration = Duration::from_secs(10);

    #[tokio::test]
    async fn a_refusal_is_told_and_the_grant_at_the_next_look() {
        // Arrange
        let fs = Arc::new(FakeFs::new());
        fs.set_root_refused(true);
        let clock = Arc::new(ManualClock::new(Timestamp::from_unix_micros(0)));
        let refused = Arc::new(watch::Sender::new(false));
        let mut answers = refused.subscribe();
        let probe = AccessProbe {
            root: PathBuf::from("root"),
            every: PERIOD,
            refused,
        };
        let watching = watch_access(
            Arc::clone(&fs),
            Some(probe),
            Arc::clone(&clock) as Arc<dyn Clock>,
            watch::Sender::new(()),
        );
        let task = tokio::spawn(watching);

        // Act
        timeout(SOON, answers.changed())
            .await
            .expect("told")
            .expect("the probe lives");
        let first = *answers.borrow_and_update();
        fs.set_root_refused(false);
        clock.tick(PERIOD);
        timeout(SOON, answers.changed())
            .await
            .expect("told")
            .expect("the probe lives");
        let second = *answers.borrow_and_update();

        // Assert
        task.abort();
        assert_eq!((first, second), (true, false));
    }
}
