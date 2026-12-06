//! The copy engine's settings: constructor values with defaults until AZ-4521 types them in the configuration.

use std::time::Duration;

/// The public proxy path takes bodies up to 100 MB (D8); a range stays well inside it.
pub const MAX_RANGE_SIZE: u64 = contracts::MAX_COPY_PIECE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopySettings {
    /// Files transferred at the same time, so a first full copy does not crowd out the main server's users.
    pub lanes: usize,
    /// Bytes asked for in one range; 1 to [`MAX_RANGE_SIZE`].
    pub range_size: u64,
    /// Files asked for in one page of the wanted list.
    pub page_size: u32,
    /// Listed files one step looks at, held ones included; a step that reaches it stops and the next one continues
    /// from there, so a pass over a long list spans several steps.
    pub scan_budget: u32,
    /// Bytes the held copies may take; `None` is no limit.
    pub space_limit: Option<u64>,
    /// Bytes that must stay free on the volume.
    pub free_floor: u64,
    /// The first pause after the main server was unreachable or refused the credential; it doubles up to `backoff_max`.
    pub backoff_base: Duration,
    pub backoff_max: Duration,
    /// Bytes sent in one piece of a repair offer; 1 to [`MAX_RANGE_SIZE`], so a piece fits the public proxy's body limit.
    pub piece_size: u64,
    /// Stored bytes one self-check step reads at most (at least one copy per step), so the self-check is paced like
    /// 04's scrub (`scrub_max_rate`): a step checks this much, the run loop spaces the steps.
    pub check_budget: u64,
}

impl Default for CopySettings {
    fn default() -> Self {
        CopySettings {
            lanes: 2,
            range_size: 16 << 20,
            page_size: 500,
            scan_budget: 10_000,
            space_limit: None,
            free_floor: 10 << 30,
            backoff_base: Duration::from_secs(30),
            backoff_max: Duration::from_secs(30 * 60),
            piece_size: 64 << 20,
            check_budget: 512 << 20,
        }
    }
}

impl CopySettings {
    /// The settings with every value inside its bounds: at least one lane, a range and a repair piece of 1 to [`MAX_RANGE_SIZE`] bytes,
    /// a page and a scan budget of at least one file, a maximum pause not below the first one, a check budget of at
    /// least one byte.
    pub fn bounded(self) -> Self {
        CopySettings {
            lanes: self.lanes.max(1),
            range_size: self.range_size.clamp(1, MAX_RANGE_SIZE),
            page_size: self.page_size.max(1),
            scan_budget: self.scan_budget.max(1),
            backoff_max: self.backoff_max.max(self.backoff_base),
            piece_size: self.piece_size.clamp(1, MAX_RANGE_SIZE),
            check_budget: self.check_budget.max(1),
            ..self
        }
    }
}
