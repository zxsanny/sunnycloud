//! The status and its events (AC-6).

use super::*;

/// Keeps every event.
#[derive(Default)]
struct Events(Mutex<Vec<DaemonStatus>>);

impl StatusSink for Events {
    fn send(&self, event: StatusEvent) {
        self.0.lock().expect("events").push(event.status);
    }
}

impl Events {
    fn take(&self) -> Vec<DaemonStatus> {
        std::mem::take(&mut self.0.lock().expect("events"))
    }
}

async fn subscribed(daemon: &Daemon<LinuxFs>) -> Arc<Events> {
    let events = Arc::<Events>::default();
    let sink = Arc::clone(&events) as Arc<dyn StatusSink>;
    daemon.control.subscribe(sink).await.expect("subscribed");
    events
}

#[tokio::test]
async fn a_pause_and_a_resume_are_one_full_event_each_before_the_answer() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    let events = subscribed(&daemon).await;
    let control = Arc::clone(&daemon.control);
    tokio::spawn(async move { control.run().await });

    // Act
    daemon.control.pause(id(pair)).await.expect("paused");
    let paused = events.take();
    daemon.control.resume(id(pair)).await.expect("resumed");
    let resumed = events.take();
    daemon.control.resume(id(pair)).await.expect("no change");
    sleep(Duration::from_millis(1200)).await;

    // Assert
    let states = |events: &[DaemonStatus]| -> Vec<_> {
        events.iter().map(|status| status.pairs[0].state).collect()
    };
    assert_eq!(states(&paused), [PairState::Paused]);
    assert_eq!(states(&resumed), [PairState::Active]);
    assert_eq!(resumed[0], daemon.status().await);
    assert_eq!(resumed[0].server_url.as_deref(), Some(URL));
    assert!(resumed[0].account.is_some());
    assert_eq!(events.take(), [], "nothing else changed");
}

#[tokio::test]
async fn what_changes_without_a_call_is_told_in_few_events() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    let events = subscribed(&daemon).await;
    let control = Arc::clone(&daemon.control);
    tokio::spawn(async move { control.run().await });

    // Act
    for n in 0..2000 {
        super::lists::refuse(&daemon, pair, &format!("file {n}"));
        if n % 100 == 0 {
            tokio::task::yield_now().await;
        }
    }

    // Assert
    until("the last count is told", async || {
        let last = events.0.lock().expect("events").last().cloned();
        last.is_some_and(|status| status.problem_count == 2000)
    })
    .await;
    let count = events.take().len();
    assert!(count <= 5, "{count} events");
}

#[tokio::test]
async fn nothing_is_sent_to_a_subscriber_that_is_gone() {
    // Arrange
    let daemon = daemon().await;
    let pair = daemon.pair("root").await;
    let gone = subscribed(&daemon).await;
    let there = subscribed(&daemon).await;
    let weak = Arc::downgrade(&gone);
    drop(gone);

    // Act
    daemon.control.pause(id(pair)).await.expect("paused");

    // Assert
    assert!(weak.upgrade().is_none());
    assert_eq!(there.take().len(), 1);
}

#[tokio::test]
async fn a_sign_out_by_the_server_is_told() {
    // Arrange
    let daemon = daemon().await;
    let events = subscribed(&daemon).await;
    let control = Arc::clone(&daemon.control);
    tokio::spawn(async move { control.run().await });
    sleep(Duration::from_millis(20)).await;

    // Act
    daemon.session.note_sync_error(&SyncError::Unauthorized);

    // Assert
    until("the event", async || {
        let events = events.0.lock().expect("events");
        events.last().is_some_and(|status| status.account.is_none())
    })
    .await;
}
