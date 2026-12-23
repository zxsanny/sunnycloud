//! What an engine process gives up before it reads its first byte.

use std::fs;

use landlock::{
    ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus,
    Scope, path_beneath_rules,
};

use crate::MEMORY;
use crate::error::OfficeError;
use crate::sys::{Limit, disable_dumps, set_limit};

const OPEN_FILES: u64 = 256;
/// Newer rights of the kernel are not used; one that lacks some of these still enforces the rest.
const RIGHTS: ABI = ABI::V6;

/// Shuts the process off from files, network and other processes, for good and for every program it starts. Only the
/// folders in `reads` stay open, to read and to run.
pub fn enter(reads: &[&str]) -> Result<(), OfficeError> {
    // Out of memory, the machine ends an engine before anything else.
    fs::write("/proc/self/oom_score_adj", "1000").map_err(OfficeError::io(
        "put the engine first in line when memory ends",
    ))?;
    disable_dumps().map_err(OfficeError::io("switch dumps off"))?;
    for (limit, value) in [
        (Limit::CoreDump, 0),
        // A file it makes can only lie in memory.
        (Limit::FileSize, MEMORY),
        (Limit::OpenFiles, OPEN_FILES),
    ] {
        set_limit(limit, value).map_err(OfficeError::io("limit the engine"))?;
    }
    let status = Ruleset::default()
        .handle_access(AccessFs::from_all(RIGHTS))?
        .handle_access(AccessNet::from_all(RIGHTS))?
        .scope(Scope::from_all(RIGHTS))?
        .create()?
        .add_rules(path_beneath_rules(
            reads,
            AccessFs::Execute | AccessFs::ReadFile | AccessFs::ReadDir,
        ))?
        .restrict_self()?;
    if status.ruleset == RulesetStatus::NotEnforced {
        return Err(OfficeError::NoLandlock);
    }
    Ok(())
}

/// What a built-in engine gives up besides: starting processes, and more memory than an engine may take. A JavaScript
/// engine starts threads and reserves far more than it uses, so there only the supervisor holds both.
pub fn enter_built_in() -> Result<(), OfficeError> {
    enter(&[])?;
    for (limit, value) in [(Limit::Processes, 0), (Limit::Memory, MEMORY)] {
        set_limit(limit, value).map_err(OfficeError::io("limit the built-in engine"))?;
    }
    Ok(())
}
