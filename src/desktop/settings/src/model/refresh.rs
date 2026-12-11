//! When the window asks for the status itself: only when the daemon sent no event for a while (15 §4).

use std::time::{Duration, Instant};

pub const INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug)]
pub struct Refresh {
    /// `None` while the window is not connected or waits for an answer.
    next: Option<Instant>,
}

impl Refresh {
    pub fn new() -> Self {
        Self { next: None }
    }

    /// A status arrived, as an event or as an answer, or a question for it failed.
    pub fn heard(&mut self, now: Instant) {
        self.next = Some(now + INTERVAL);
    }

    /// A question for the status is on its way, or there is nobody to ask.
    pub fn hold(&mut self) {
        self.next = None;
    }

    pub fn next(&self) -> Option<Instant> {
        self.next
    }
}

impl Default for Refresh {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the clock from `start` for `length`, with events at `events`; answers come at once.
    fn questions(start: Instant, length: Duration, events: &[Duration]) -> Vec<Duration> {
        let mut refresh = Refresh::new();
        refresh.heard(start);
        let mut asked = Vec::new();
        let mut passed = Duration::ZERO;
        while passed < length {
            passed += Duration::from_millis(100);
            let now = start + passed;
            if events.contains(&passed) {
                refresh.heard(now);
            }
            if refresh.next().is_some_and(|next| next <= now) {
                asked.push(passed);
                refresh.hold();
                refresh.heard(now);
            }
        }
        asked
    }

    #[test]
    fn nothing_is_asked_while_events_come_and_every_two_seconds_after_the_last() {
        // Arrange
        let events: Vec<Duration> = (1..=10).map(Duration::from_secs).collect();

        // Act
        let asked = questions(Instant::now(), Duration::from_secs(20), &events);

        // Assert
        let expected: Vec<Duration> = [12, 14, 16, 18, 20].map(Duration::from_secs).into();
        assert_eq!(asked, expected);
    }

    #[test]
    fn questions_stop_when_events_come_again() {
        // Arrange
        let events: Vec<Duration> = (5..=10).map(Duration::from_secs).collect();

        // Act
        let asked = questions(Instant::now(), Duration::from_secs(10), &events);

        // Assert
        assert_eq!(asked, [2, 4].map(Duration::from_secs));
    }

    #[test]
    fn a_question_on_its_way_is_not_asked_again() {
        // Arrange
        let mut refresh = Refresh::new();
        refresh.heard(Instant::now());

        // Act
        refresh.hold();

        // Assert
        assert_eq!(refresh.next(), None);
    }
}
