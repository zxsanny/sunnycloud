//! One workbook as everybody in its room holds it: a file, and the edits made since in one order. The engine that reads
//! both runs in the Office process.
//!
//! The server only counts and keeps the edits; what is in one is the engine's business.

use std::path::Path;
use std::time::{Duration, Instant};

use contracts::LiveEnd;
use office_shared::{excel as ask, split};
use sc_clock::Timestamp;
use sc_observability::log_warn;

use crate::content::NotWritten;
use crate::office::{OfficeError, OfficeFile};
use crate::text::EditRefused;

/// An edit that takes longer ends the engine.
const EDIT_WAIT: Duration = Duration::from_secs(30);
/// For making the log again: this, and as much more for every edit in it.
const FOLLOW_WAIT: Duration = Duration::from_secs(60);
const FOLLOW_EACH: Duration = Duration::from_secs(1);

/// Edits, and bytes of them, after which the file they were made on is left behind at the next save. Everybody who
/// comes in makes all of them again.
const MANY: usize = 300;
const LONG: usize = 4 << 20;
/// The same for how long they took.
const SLOW: Duration = Duration::from_secs(10);

pub(crate) struct ExcelFile {
    file: OfficeFile,
    /// How many edits of the log the file has in it.
    file_at: u64,
    /// The time in its formulas, in days since the end of 1899.
    now: f64,
    /// The log from this place on: some of it may be older than the file, for people who lost their connection.
    log_from: u64,
    log: Vec<Vec<u8>>,
    /// How long the engine took for the edits the file does not have in it.
    took: Duration,
}

impl ExcelFile {
    pub(crate) async fn open(
        office: &Path,
        file: Vec<u8>,
        now: Timestamp,
    ) -> Result<Self, LiveEnd> {
        let file = OfficeFile::open(office, office_shared::EXCEL, file).await?;
        Self::start(file, 0, excel_time(now), Vec::new()).await
    }

    pub(crate) async fn restore(office: &Path, journal: &[Vec<u8>]) -> Result<Self, LiveEnd> {
        let (state, since) = journal.split_first().ok_or(LiveEnd::Failed)?;
        let State {
            at,
            now,
            file,
            log: before,
        } = read_state(state).ok_or(LiveEnd::Failed)?;
        let log: Vec<Vec<u8>> = before.into_iter().chain(since.iter().cloned()).collect();
        // It was opened before, so a refusal now is the process's fault, not the file's.
        let file = OfficeFile::open(office, office_shared::EXCEL, file.to_vec())
            .await
            .map_err(|_| LiveEnd::Failed)?;
        Self::start(file, at, now, log).await
    }

    async fn start(
        mut file: OfficeFile,
        at: u64,
        now: f64,
        log: Vec<Vec<u8>>,
    ) -> Result<Self, LiveEnd> {
        let entries: Vec<u8> = log.iter().flat_map(|entry| behind_length(entry)).collect();
        let payload: [&[u8]; 3] = [&at.to_le_bytes(), &now.to_le_bytes(), &entries];
        let count = u32::try_from(log.len()).unwrap_or(u32::MAX);
        let wait = FOLLOW_WAIT + FOLLOW_EACH.saturating_mul(count);
        let start = Instant::now();
        let followed = file.engine.ask(ask::FOLLOW, &payload, wait);
        if let Err(error) = followed.await {
            log_warn!("the edits of a workbook were not made again", err = &error);
            return Err(LiveEnd::Failed);
        }
        Ok(ExcelFile {
            file,
            file_at: at,
            now,
            log_from: at,
            log,
            took: start.elapsed(),
        })
    }

    fn seen(&self) -> u64 {
        self.log_from + self.log.len() as u64
    }

    /// The log from a place on.
    fn since(&self, place: u64) -> Option<&[Vec<u8>]> {
        let from = place.checked_sub(self.log_from)?;
        self.log.get(usize::try_from(from).ok()?..)
    }

    /// `update` starts with how many edits its author had seen.
    pub(crate) async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, EditRefused> {
        let start = Instant::now();
        let payload: [&[u8]; 1] = [&update];
        let asked = self.file.engine.ask(ask::PROPOSE, &payload, EDIT_WAIT);
        match asked.await {
            Ok(entry) => {
                self.took += start.elapsed();
                self.log.push(entry.clone());
                Ok(entry)
            }
            Err(OfficeError::Refused(why)) => Err(EditRefused::NotTaken(why)),
            Err(error) => {
                log_warn!("an edit ended the engine of its workbook", err = &error);
                Err(EditRefused::Broken)
            }
        }
    }

    /// For a copy that has seen `known` edits, as a u64, those after it; for any other the file and all since.
    pub(crate) fn state(&self, known: &[u8]) -> Result<Vec<u8>, EditRefused> {
        let known = match known {
            [] => None,
            known => {
                let place = <[u8; 8]>::try_from(known).map_err(|_| EditRefused::Unreadable)?;
                let place = u64::from_le_bytes(place);
                if place > self.seen() {
                    return Err(EditRefused::Unreadable);
                }
                self.since(place).map(|since| (place, &[][..], since))
            }
        };
        let all = || {
            let since = self.since(self.file_at).unwrap_or_default();
            (self.file_at, self.file.original(), since)
        };
        let (at, file, since) = known.unwrap_or_else(all);
        let mut state = at.to_le_bytes().to_vec();
        state.extend(self.now.to_le_bytes());
        state.extend(behind_length(file));
        state.extend(since.iter().flat_map(|entry| behind_length(entry)));
        Ok(state)
    }

    pub(crate) async fn save(&mut self) -> Result<Vec<u8>, NotWritten> {
        let since = self.since(self.file_at).unwrap_or_default();
        let (count, length) = (since.len(), since.iter().map(Vec::len).sum::<usize>());
        let gone = if count == 0 {
            Vec::new()
        } else {
            let gone = self.file.engine.ask(ask::REMOVED, &[], EDIT_WAIT);
            gone.await.map_err(|error| {
                log_warn!("an engine did not name the removed sheets", err = &error);
                NotWritten::Broken
            })?
        };
        let file = self.file.save(&gone).await?;
        if count > MANY || length > LONG || self.took > SLOW {
            let saved: [&[u8]; 1] = [&file];
            let renewed = self.file.engine.ask(ask::RENEW, &saved, EDIT_WAIT);
            if let Err(error) = renewed.await {
                log_warn!("an engine did not open what it saved", err = &error);
                return Err(NotWritten::Broken);
            }
            let old = self
                .since(self.file_at)
                .map_or(0, |since| self.log.len() - since.len());
            self.log.drain(..old);
            self.log_from = self.file_at;
            self.file_at = self.seen();
            self.took = Duration::ZERO;
            self.file.went_on_from(file.clone());
        }
        Ok(file)
    }
}

fn behind_length(bytes: &[u8]) -> impl Iterator<Item = u8> {
    // A file and an edit are far below 4 GiB: both have come through a smaller limit.
    let length = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    length
        .to_le_bytes()
        .into_iter()
        .chain(bytes.iter().copied())
}

fn excel_time(now: Timestamp) -> f64 {
    const DAY_MICROS: f64 = 86_400_000_000.0;
    const FIRST_OF_1970: f64 = 25_569.0;
    // Exact: a double holds microseconds of this and the next century whole.
    #[allow(clippy::cast_precision_loss)]
    let micros = now.as_unix_micros() as f64;
    FIRST_OF_1970 + micros / DAY_MICROS
}

struct State<'a> {
    /// How many edits the file has in it.
    at: u64,
    now: f64,
    file: &'a [u8],
    /// The edits after them.
    log: Vec<Vec<u8>>,
}

fn read_state(state: &[u8]) -> Option<State<'_>> {
    let (at, rest) = state.split_first_chunk()?;
    let (now, rest) = rest.split_first_chunk()?;
    let (file, mut rest) = split(rest)?;
    let mut log = Vec::new();
    while !rest.is_empty() {
        let (entry, after) = split(rest)?;
        log.push(entry.to_vec());
        rest = after;
    }
    Some(State {
        at: u64::from_le_bytes(*at),
        now: f64::from_le_bytes(*now),
        file,
        log,
    })
}
