//! macOS keeps everything on the screen to the main thread (14 §5): it runs the loop of the application, and the
//! daemon runs on a thread beside it. The process ends when the daemon does.

use std::process::ExitCode;
use std::thread::JoinHandle;
use std::{io, panic, process, thread};

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

/// What the main thread of a program has, which a new one does not.
const STACK: usize = 8 * 1024 * 1024;

pub(crate) fn run_beside(daemon: fn() -> u8) -> ExitCode {
    let Some(main) = MainThreadMarker::new() else {
        return ExitCode::from(daemon());
    };
    let app = NSApplication::sharedApplication(main);
    // A menu bar program: no Dock icon and no menus of its own.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let beside: io::Result<JoinHandle<()>> = thread::Builder::new()
        .name("daemon".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let code = panic::catch_unwind(daemon).unwrap_or(101);
            process::exit(code.into());
        });
    if let Err(error) = beside {
        eprintln!("the daemon cannot start: {error}");
        return ExitCode::FAILURE;
    }
    app.run();
    ExitCode::FAILURE
}
