use clap::Subcommand;

use super::{ConfirmArgs, Confirmation};

/// Run on a data server (ADR-019), never on the main server.
#[derive(Debug, Subcommand)]
pub enum DataServerCommand {
    /// Run this machine as a data server: join with the setup's code on the first start, then copy without being asked.
    Run,
    /// End a mass-delete stop: removals resume, each after its own delay.
    ReleaseFreeze(ConfirmArgs),
    /// Keep every file a mass-delete stop holds, and end the stop.
    KeepFiles,
    /// List what a takeover would lack: key, key check, secrets, token, newest key bundle, matching release.
    Check,
}

impl DataServerCommand {
    pub(super) fn route(&self) -> &'static str {
        match self {
            DataServerCommand::Run => "/cli/data-server-run",
            DataServerCommand::ReleaseFreeze(_) => "/cli/data-server-release-freeze",
            DataServerCommand::KeepFiles => "/cli/data-server-keep-files",
            DataServerCommand::Check => "/cli/data-server-check",
        }
    }

    pub(super) fn confirmation(&self) -> Option<Confirmation> {
        match self {
            DataServerCommand::ReleaseFreeze(confirm) => Some(Confirmation {
                yes: confirm.yes,
                action: "Release the mass-delete stop (the files it holds are removed after their delay)"
                    .to_owned(),
            }),
            DataServerCommand::Run | DataServerCommand::KeepFiles | DataServerCommand::Check => {
                None
            }
        }
    }
}
