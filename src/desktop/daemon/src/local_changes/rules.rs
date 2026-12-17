//! Which paths of a pair are synced: gitignore grammar relative to the pair root (AC-66).

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use sc_names::is_sealed_name;

use crate::delete_guard::SENTINEL_NAME;
use crate::platform_fs::TEMP_PREFIX;

/// What Finder writes into any folder it shows: view settings of one computer (D46).
pub(crate) const FINDER_SETTINGS: &str = ".DS_Store";

/// Lock and scratch files of common editors, and Finder's settings. They come first, so a user rule can bring one back.
const DEFAULTS: [&str; 8] = [
    "~$*",
    ".~lock.*#",
    "*.tmp",
    "*.swp",
    "*.swo",
    "*.swx",
    ".#*",
    FINDER_SETTINGS,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("rules text invalid at line {line}")]
pub struct RulesInvalid {
    /// Counted from 1.
    pub line: u32,
}

#[derive(Clone, Debug)]
pub struct Rules {
    matcher: Gitignore,
}

impl Rules {
    /// Fails on the first bad line; the caller keeps its previous rules.
    pub fn parse(text: &str, case_insensitive: bool) -> Result<Self, RulesInvalid> {
        let mut builder = GitignoreBuilder::new("");
        let at = |line: usize| RulesInvalid {
            line: u32::try_from(line).unwrap_or(u32::MAX),
        };
        // Otherwise `a[` silently means a file of that name.
        builder.allow_unclosed_class(false);
        builder
            .case_insensitive(case_insensitive)
            .map_err(|_| at(0))?;
        for pattern in DEFAULTS {
            builder.add_line(None, pattern).map_err(|_| at(0))?;
        }
        let mut lines = 0;
        for (i, line) in text.lines().enumerate() {
            lines = i + 1;
            builder.add_line(None, line).map_err(|_| at(lines))?;
        }
        let matcher = builder.build().map_err(|_| at(lines))?;
        Ok(Self { matcher })
    }

    /// `rel_path` is `/`-separated and relative to the pair root. As in git, nothing below an excluded
    /// directory can be brought back by a later `!` rule.
    pub fn excludes(&self, rel_path: &str, is_dir: bool) -> bool {
        // Everything in a vault has an encrypted name, and this app has no key for it: the vault stays an empty folder.
        let never = |part: &str| part.starts_with(TEMP_PREFIX) || is_sealed_name(part);
        if rel_path == SENTINEL_NAME || rel_path.split('/').any(never) {
            return true;
        }
        rel_path
            .match_indices('/')
            .any(|(end, _)| self.ignores(&rel_path[..end], true))
            || self.ignores(rel_path, is_dir)
    }

    fn ignores(&self, rel_path: &str, is_dir: bool) -> bool {
        matches!(self.matcher.matched(rel_path, is_dir), Match::Ignore(_))
    }
}
