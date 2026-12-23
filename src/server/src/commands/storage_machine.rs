use clap::Subcommand;

/// Run on a computer that lends disk space (AZ-4743), never on the main server or a data server.
#[derive(Debug, Clone, Copy, Subcommand)]
pub enum StorageMachineCommand {
    /// Keep encrypted copies for the main server: join with the setup's code on the first start, then run by itself.
    Run,
}

impl StorageMachineCommand {
    pub(super) fn route(self) -> &'static str {
        match self {
            StorageMachineCommand::Run => "/cli/storage-machine-run",
        }
    }
}
