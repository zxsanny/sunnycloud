use std::io::{self, BufWriter};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use office_runner::{
    Kind, OfficeConfig, OfficeError, bind, enter_built_in, enter_jail, kind_of, serve, talk,
    try_engine,
};
use sc_config::ConfigSources;
use sc_observability::logging::Level;
use sc_observability::{Component, LogConfig, LogFormat, init_logging, log_error, log_info};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        [] => return run(),
        ["health"] => health(),
        ["--engine", name] => run_engine(name),
        _ => Err(OfficeError::Usage),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn config() -> Result<OfficeConfig, OfficeError> {
    let sources = ConfigSources {
        env: std::env::vars().collect(),
        ..ConfigSources::default()
    };
    Ok(OfficeConfig::load(&sources)?)
}

fn run() -> ExitCode {
    let _guard = match init_logging(LogConfig {
        format: LogFormat::Json,
        level: Level::INFO,
        component: Component::OfficeRunner,
    }) {
        Ok(guard) => guard,
        Err(error) => {
            eprintln!("cannot start logging: {error}");
            return ExitCode::FAILURE;
        }
    };
    match listen() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log_error!("office runner stopped", err = &error);
            ExitCode::FAILURE
        }
    }
}

fn listen() -> Result<(), OfficeError> {
    let io = |what| move |source| OfficeError::Io { what, source };
    let config = config()?;
    let program = std::env::current_exe().map_err(io("find this program"))?;
    // Better no process than one that says of every file that it cannot be opened.
    try_engine(&program)?;
    let listener = bind(&config)?;
    log_info!("office runner listening");
    serve(&listener, &program);
    Ok(())
}

/// Connects and says nothing: the socket is there and is served.
fn health() -> Result<(), OfficeError> {
    UnixStream::connect(config()?.socket)
        .map(drop)
        .map_err(|source| OfficeError::Io {
            what: "connect",
            source,
        })
}

/// The engine's side of one connection, which is this process's standard input and output.
fn run_engine(name: &str) -> Result<(), OfficeError> {
    let io = |what| move |source| OfficeError::Io { what, source };
    match kind_of(name).ok_or(OfficeError::Usage)? {
        Kind::BuiltIn(start) => {
            enter_built_in()?;
            talk(
                start().as_mut(),
                io::stdin().lock(),
                BufWriter::new(io::stdout().lock()),
            )
            .map_err(io("talk to the server"))
        }
        Kind::Program {
            command,
            reads,
            env,
            ..
        } => {
            enter_jail(reads)?;
            let [program, arguments @ ..] = command else {
                return Err(OfficeError::Usage);
            };
            Err(io("start the engine")(
                Command::new(program)
                    .args(arguments)
                    .envs(env.iter().copied())
                    .exec(),
            ))
        }
    }
}
