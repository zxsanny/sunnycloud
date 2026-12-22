use contracts::Role;
use sc_error::ErrorCode;
#[cfg(not(feature = "vault"))]
use sunnycloud_http_api::current_document as build_document;
#[cfg(feature = "vault")]
use sunnycloud_http_api::vault_document as build_document;

use crate::audit_commands;
use crate::build_info;
use crate::command_config;
use crate::commands::{
    AdminCommand, AuditCommand, Command, DataServerCommand, ScrubCommand, StorageMachineCommand,
    UserCommand,
};
use crate::data_server_commands;
use crate::dev_seed_commands;
use crate::doctor_command;
use crate::error::CliError;
use crate::exit::Exit;
use crate::handler::{BoxFuture, Call, Handler};
use crate::healthcheck;
use crate::identity_commands;
use crate::import_commands;
use crate::key_commands;
use crate::maintenance_commands;
use crate::media_commands;
use crate::migration;
use crate::outcome::Outcome;
use crate::scrub_commands;
use crate::serve;
use crate::storage_machine_commands;
use crate::user_commands;

/// The binary's handler: every command calls into its own module. The match has no catch-all arm, so a command added
/// to the tree without a handler does not compile.
pub struct Commands;

impl Handler for Commands {
    fn run<'a>(&'a self, call: Call<'a>) -> BoxFuture<'a, Result<Outcome, CliError>> {
        Box::pin(async move {
            command_config::check(call.command, call.services).await?;
            match call.command {
                Command::Version => Ok(version()),
                Command::Openapi => openapi(),
                Command::Healthcheck => healthcheck::probe(call.services, &call.cancel).await,
                Command::Migrate(args) => migration::run(call.command, args, call.services).await,
                Command::Serve => {
                    serve::run(call.services, call.cancel, call.terminal, call.mode).await
                }
                Command::Doctor(args) => doctor_command::run(args, call.services).await,
                Command::Admin {
                    command: AdminCommand::SetupToken,
                } => identity_commands::setup_token(call.services).await,
                Command::Admin {
                    command: AdminCommand::Create,
                } => identity_commands::create(call.services).await,
                Command::Admin {
                    command: AdminCommand::Reset { account },
                } => identity_commands::reset(account, call.services).await,
                Command::Admin {
                    command: AdminCommand::Promote { account },
                } => identity_commands::set_role(account, Role::Admin, call.services).await,
                Command::Admin {
                    command: AdminCommand::Demote { account },
                } => identity_commands::set_role(account, Role::User, call.services).await,
                Command::Admin {
                    command: AdminCommand::Invite { admin, command },
                } => identity_commands::invite(admin, command, call.services).await,
                Command::KeyCheck => key_commands::key_check(call.services).await,
                Command::Admin {
                    command: AdminCommand::KeycheckInit,
                } => key_commands::keycheck_init(call.services).await,
                Command::Admin {
                    command: AdminCommand::Rewrap(args),
                } => key_commands::rewrap(args, &call).await,
                Command::Admin {
                    command: AdminCommand::MediaRequeue { account, kind },
                } => {
                    media_commands::requeue(account.as_deref(), kind.as_deref(), call.services)
                        .await
                }
                Command::Admin {
                    command: AdminCommand::EpochBump(_),
                } => maintenance_commands::epoch_bump(call.services).await,
                Command::Admin {
                    command: AdminCommand::Restore(args),
                } => maintenance_commands::restore(args, call.services).await,
                Command::Admin {
                    command:
                        AdminCommand::User {
                            command: UserCommand::List,
                        },
                } => user_commands::list(call.services).await,
                Command::Admin {
                    command:
                        AdminCommand::User {
                            command: UserCommand::SetQuota { account, size },
                        },
                } => user_commands::set_quota(account, *size, call.services).await,
                Command::Admin {
                    command:
                        AdminCommand::User {
                            command: UserCommand::Delete { account, .. },
                        },
                } => user_commands::delete(account, call.services).await,
                Command::Admin {
                    command:
                        AdminCommand::Audit {
                            command: AuditCommand::Export { since },
                        },
                } => audit_commands::export(since, &call).await,
                Command::Admin {
                    command: AdminCommand::DevSeed,
                } => dev_seed_commands::run(call.services).await,
                Command::Admin {
                    command: AdminCommand::GcRun,
                } => maintenance_commands::gc_run(call.services).await,
                Command::Admin {
                    command: AdminCommand::MediaStats,
                } => media_commands::stats(call.services).await,
                Command::Admin {
                    command: AdminCommand::Import(args),
                } => import_commands::run(args, &call).await,
                Command::Admin {
                    command: AdminCommand::DataServers,
                } => data_server_commands::list(call.services).await,
                Command::Admin {
                    command: AdminCommand::KeyGateOverride { key_id, .. },
                } => data_server_commands::key_gate_override(*key_id, call.services).await,
                Command::DataServer {
                    command: DataServerCommand::Run,
                } => data_server_commands::run(call.services, call.cancel).await,
                Command::DataServer {
                    command: DataServerCommand::ReleaseFreeze(_),
                } => data_server_commands::release_freeze(call.services).await,
                Command::DataServer {
                    command: DataServerCommand::KeepFiles,
                } => data_server_commands::keep_files(call.services).await,
                Command::DataServer {
                    command: DataServerCommand::Check,
                } => data_server_commands::check(call.services).await,
                Command::StorageMachine {
                    command: StorageMachineCommand::Run,
                } => storage_machine_commands::run(call.services, call.cancel).await,
                Command::Scrub {
                    command: ScrubCommand::Run { full, rate },
                } => scrub_commands::run(*full, *rate, &call).await,
                Command::Scrub {
                    command: ScrubCommand::Status,
                } => scrub_commands::status(call.services).await,
            }
        })
    }
}

fn version() -> Outcome {
    Outcome::success()
        .field("version", build_info::VERSION)
        .field(
            "commit",
            option_env!("SUNNYCLOUD_GIT_COMMIT").unwrap_or("unknown"),
        )
}

/// The document of this build, byte for byte as `GET /api/v1/openapi.json` serves it. It comes from the route
/// registry alone, so no service, database or key is built. A v1.2 build (feature `vault`) lists the vault operations.
fn openapi() -> Result<Outcome, CliError> {
    let document = build_document();
    let text = std::str::from_utf8(document.as_bytes()).map_err(|error| CliError::Operator {
        code: ErrorCode::Internal.as_str(),
        detail: format!("the OpenAPI document is not UTF-8: {error}"),
        exit: Exit::Failed,
    })?;
    Ok(Outcome::success().document(text))
}
