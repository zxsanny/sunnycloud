//! The `sunnycloud` operator CLI: command tree, exit codes, `--json` envelope, confirmation guard, one-time
//! secret writer, cooperative Ctrl-C and the lazy service context.
//!
//! Contract: `_docs/02_document/contracts/12_operator_cli/operator_command_surface.md`. The binary is `main.rs`;
//! this library exists so the command tests run the same entry point ([`execute`]) with injected streams,
//! services and handler.

mod audit_commands;
pub mod build_info;
mod command_config;
pub mod commands;
mod context;
mod data_server_commands;
mod database_check;
mod dev_seed_commands;
mod dev_seed_login;
mod dispatch;
mod doctor_command;
mod epoch_check;
mod error;
mod exit;
mod guard;
mod handler;
mod healthcheck;
mod identity_commands;
mod import_commands;
mod import_source;
pub mod janitor;
mod key_commands;
mod log;
mod maintenance_commands;
mod media_commands;
mod migration;
mod missing_blobs_check;
mod operator_log;
mod outcome;
mod output;
mod quota_drift_check;
pub mod root;
mod run;
mod scrub_commands;
mod secret;
mod serve;
mod settings;
mod storage_machine_commands;
mod terminal;
mod user_commands;
mod utc_arg;
mod wiring;

use std::ffi::OsString;

pub use command_config::{ConfigCheck, KeyGroup, ServeSettings, load_scoped};
pub use context::{ContextBuilder, ServiceContext};
pub use dispatch::Commands;
pub use doctor_command::{CheckFinding, CheckSelection, findings_value, report, run_checks};
pub use error::CliError;
pub use exit::Exit;
pub use handler::{BoxFuture, Call, Handler};
pub use log::StderrSink;
pub use operator_log::OperatorLog;
pub use outcome::{Class, Outcome};
pub use run::{CliEnv, run};
pub use secret::OneTimeSecret;
pub use settings::CliSettings;
pub use terminal::Terminal;
pub use wiring::process_env;

/// Runs one command on a fresh runtime and returns the process exit code.
pub fn execute(args: Vec<OsString>, env: &CliEnv) -> u8 {
    match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime.block_on(run(args, env)),
        Err(error) => {
            eprintln!("error: cannot start the async runtime: {error}");
            Exit::Failed.code()
        }
    }
}
