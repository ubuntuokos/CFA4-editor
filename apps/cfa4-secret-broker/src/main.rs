//! cfa4-secret-broker daemon entrypoint (D-SB1..D-SB3).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::io;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

use cfa4_secret_broker::{KdfParams, harden_process};
use cfa4_secret_broker_bin::{Command, USAGE, parse_args, run_init, run_serve};

fn main() -> ExitCode {
    // Harden immediately before touching any vault or socket (RLIMIT_CORE=0, PR_SET_DUMPABLE=0, umask 0077).
    if let Err(e) = harden_process() {
        eprintln!("cfa4-secret-broker: hardening failed: {e}");
        return ExitCode::from(1);
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cfa4-secret-broker: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    match cmd {
        Command::Version => {
            println!("cfa4-secret-broker {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::Help => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Command::Init { vault } => match run_init(vault, io::stdin().lock(), KdfParams::default()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("cfa4-secret-broker: {e}");
                ExitCode::from(1)
            }
        },
        Command::Serve { socket, vault, idle_timeout, audit_log, allow_helpers, auth_mode, polkit_action_id } => {
            let shutdown = AtomicBool::new(false);
            match run_serve(socket, vault, idle_timeout, audit_log, allow_helpers, auth_mode, polkit_action_id, &shutdown) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("cfa4-secret-broker: {e}");
                    ExitCode::from(1)
                }
            }
        }
    }
}
