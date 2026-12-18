//! The check-in message of D14: "all well" only when the status was evaluated and no alarm is in force; otherwise a
//! failure carrying alarm codes and counts, one `<code> <count>` line each. Never an id, a name, an address or a
//! secret (AC-8, AC-9).

use contracts::{AlarmCode, CopyStatusItem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckInMessage {
    AllWell,
    Failure(String),
}

impl CheckInMessage {
    /// `None`: the status could not be evaluated (unreadable, failed or timed out), never "all well".
    pub fn from_status(status: Option<&CopyStatusItem>) -> Self {
        let Some(status) = status else {
            return CheckInMessage::Failure(format!("{} 1", AlarmCode::StatusUnknown.name()));
        };
        if status.alarms.is_empty() {
            return CheckInMessage::AllWell;
        }
        let lines: Vec<String> = status
            .alarms
            .iter()
            .map(|alarm| format!("{} {}", alarm.code.name(), alarm.count))
            .collect();
        CheckInMessage::Failure(lines.join("\n"))
    }

    /// The main server's message: every data server's alarms, counts added up per code, so one data server's
    /// alarm is the main machine's failure too. `None`: the site status could not be read, never "all well".
    pub fn from_site(items: Option<&[CopyStatusItem]>) -> Self {
        let Some(items) = items else {
            return CheckInMessage::from_status(None);
        };
        let mut counts: Vec<(AlarmCode, u64)> = Vec::new();
        for alarm in items.iter().flat_map(|item| &item.alarms) {
            match counts.iter_mut().find(|(code, _)| *code == alarm.code) {
                Some((_, count)) => *count = count.saturating_add(alarm.count),
                None => counts.push((alarm.code, alarm.count)),
            }
        }
        if counts.is_empty() {
            return CheckInMessage::AllWell;
        }
        let lines: Vec<String> = counts
            .iter()
            .map(|(code, count)| format!("{} {count}", code.name()))
            .collect();
        CheckInMessage::Failure(lines.join("\n"))
    }
}
