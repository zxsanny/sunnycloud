use std::ffi::OsString;
use std::sync::Arc;
use std::time::Instant;

use clap::Parser;
use clap::error::ErrorKind;
use sc_clock::Clock;
use sc_error::ErrorCode;
use sc_observability::{LineSink, subscriber};
use tokio::signal::unix::{SignalKind, signal};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::Dispatch;
use tracing::instrument::WithSubscriber;

use crate::commands::{Cli, Command, DataServerCommand};
use crate::context::ServiceContext;
use crate::error::CliError;
use crate::exit::Exit;
use crate::guard;
use crate::handler::{Call, Handler};
use crate::log::command_finished;
use crate::outcome::Outcome;
use crate::output::{Mode, print_error, print_outcome};
use crate::settings::CliSettings;
use crate::terminal::Terminal;

/// Everything one run of the CLI touches from outside: streams, services, the command handler and the log sink.
pub struct CliEnv {
    pub terminal: Terminal,
    pub services: ServiceContext,
    pub handler: Arc<dyn Handler>,
    pub log_sink: Arc<dyn LineSink>,
    pub clock: Arc<dyn Clock>,
}

/// Parses, guards, runs the handler, prints, logs one line and returns the exit code.
pub async fn run(args: Vec<OsString>, env: &CliEnv) -> u8 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => return print_parse_error(env, &error),
    };
    let mode = if cli.json { Mode::Json } else { Mode::Text };
    let started = Instant::now();

    let (settings, settings_error) = CliSettings::resolve(&env.services).await;
    if let Some(error) = settings_error {
        report_io(
            env,
            env.terminal.write_stderr(&format!(
                "warning: settings unavailable ({error}); using the compiled defaults for logging and confirmation\n"
            )),
        );
    }
    let (log_subscriber, _log_stats) = subscriber(
        settings.log_config(),
        Arc::clone(&env.clock),
        Arc::clone(&env.log_sink),
    );
    let dispatch = Dispatch::new(log_subscriber);

    let result = match install_for_spawned_tasks(&cli.command, &dispatch) {
        Ok(()) => {
            execute(&cli.command, env, settings, mode)
                .with_subscriber(dispatch.clone())
                .await
        }
        Err(error) => Err(error),
    };
    let (exit, error) = match result {
        Ok(outcome) => {
            let exit = outcome.exit();
            match print_outcome(&env.terminal, mode, outcome) {
                Ok(()) => (exit, None),
                Err(error) => {
                    report_io(
                        env,
                        env.terminal
                            .write_stderr(&format!("error: cannot write the result: {error}\n")),
                    );
                    (Exit::Failed, None)
                }
            }
        }
        Err(error) => {
            report_io(env, print_error(&env.terminal, mode, &error));
            (error.exit(), Some(error))
        }
    };

    if settings.format == sc_observability::LogFormat::Json {
        tracing::dispatcher::with_default(&dispatch, || {
            command_finished(
                cli.command.route(),
                exit,
                started.elapsed(),
                error
                    .as_ref()
                    .map(|error| error as &(dyn std::error::Error + 'static)),
            );
        });
    }
    exit.code()
}

/// A subscriber attached to the command future is not inherited by `tokio::spawn`ed tasks, and `serve` runs its
/// request handlers, connections and janitor loops on spawned tasks (AZ-4318). `serve` is one process-long run, so
/// it alone also installs its subscriber as the process default; every other command, and every in-process run in
/// a test, keeps the per-future subscriber and its own sink.
fn install_for_spawned_tasks(command: &Command, dispatch: &Dispatch) -> Result<(), CliError> {
    if !matches!(command, Command::Serve) {
        return Ok(());
    }
    tracing::dispatcher::set_global_default(dispatch.clone()).map_err(|error| CliError::Operator {
        code: ErrorCode::Internal.as_str(),
        detail: format!("cannot install the log subscriber for spawned tasks: {error}"),
        exit: Exit::Failed,
    })
}

async fn execute(
    command: &Command,
    env: &CliEnv,
    settings: CliSettings,
    mode: Mode,
) -> Result<Outcome, CliError> {
    if let Some(confirmation) = command.confirmation() {
        guard::confirm(&env.terminal, &confirmation, settings.confirm_required)?;
    }
    let cancel = CancellationToken::new();
    let _interrupt = SignalWatch::start(SignalKind::interrupt(), cancel.clone())?;
    // A container or service manager stops these with SIGTERM, which a container's first process otherwise ignores;
    // `serve` watches it itself.
    let _terminate = matches!(
        command,
        Command::StorageMachine { .. }
            | Command::DataServer {
                command: DataServerCommand::Run
            }
    )
    .then(|| SignalWatch::start(SignalKind::terminate(), cancel.clone()))
    .transpose()?;
    env.handler
        .run(Call {
            command,
            services: &env.services,
            cancel,
            terminal: &env.terminal,
            mode,
        })
        .await
}

fn print_parse_error(env: &CliEnv, error: &clap::Error) -> u8 {
    let text = error.render().to_string();
    match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            report_io(env, env.terminal.write_stdout(&text));
            Exit::Success.code()
        }
        _ => {
            report_io(env, env.terminal.write_stderr(&text));
            Exit::Usage.code()
        }
    }
}

/// A failed write to the operator's terminal is reported on stderr; when stderr itself is gone there is no
/// channel left to report on.
fn report_io(env: &CliEnv, result: std::io::Result<()>) {
    if let Err(error) = result {
        drop(
            env.terminal
                .write_stderr(&format!("error: cannot write output: {error}\n")),
        );
    }
}

/// The first signal of its kind triggers the token handed to the handler; the process keeps running until the handler
/// returns. Later ones are absorbed the same way.
struct SignalWatch(JoinHandle<()>);

impl SignalWatch {
    fn start(kind: SignalKind, cancel: CancellationToken) -> Result<Self, CliError> {
        let mut received = signal(kind).map_err(|error| CliError::Operator {
            code: ErrorCode::Internal.as_str(),
            detail: format!("cannot install a signal handler: {error}"),
            exit: Exit::Failed,
        })?;
        Ok(Self(tokio::spawn(async move {
            while received.recv().await.is_some() {
                cancel.cancel();
            }
        })))
    }
}

impl Drop for SignalWatch {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_other_than_serve_installs_no_process_default() {
        // Arrange
        let dispatch = Dispatch::none();

        // Act
        let result = install_for_spawned_tasks(&Command::Openapi, &dispatch);

        // Assert
        assert!(result.is_ok() && !tracing::dispatcher::has_been_set());
    }
}
