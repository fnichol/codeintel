//! The program's command line processing.
//!
//! This module is concerned with reading the process' inputs such as environment variables, current
//! working directory, etc., running a command, and returning a suitable exit code.

pub mod command;
pub mod error;
pub mod helper;
pub mod output;

use std::{ffi::OsString, path::PathBuf};

use clap::{CommandFactory, FromArgMatches, Parser};
use etcetera::BaseStrategy;

use crate::resolve::probe::Env;
use command::Command;
use error::CommandError;
use helper::CommandHelper;
use output::{OutputMode, Ui};

/// Code intelligence for coding agents, from the language servers you already use
#[derive(Parser)]
#[command(name = "codeintel")]
struct Cli {
    /// Print JSON output
    #[arg(long, global = true)]
    json: bool,
    /// Work in the project at DIR
    #[arg(short = 'C', value_name = "DIR", global = true)]
    directory: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

/// Environment and state when process was invoked.
#[derive(Debug)]
pub struct ProcessInputs {
    /// Set of environment variables.
    pub env: Env,
    /// Current working directory.
    pub cwd: PathBuf,
    /// Path to data directory.
    pub data_dir: PathBuf,
}

/// Collects process environment, parses command line arguments, and invokes desired command.
pub struct CliRunner {
    args: Vec<OsString>,
    inputs: Result<ProcessInputs, CommandError>,
    version: &'static str,
}

impl CliRunner {
    /// Initializes runner with state and environment.
    pub fn init() -> Self {
        Self {
            args: std::env::args_os().collect(),
            inputs: read_process_inputs(),
            version: "",
        }
    }

    /// Sets program version.
    pub fn version(self, version: &'static str) -> Self {
        Self { version, ..self }
    }

    /// Runs command and returns exit code suitable for process exit.
    ///
    /// Several key activities are performed:
    ///
    /// * parse command line arguments
    /// * determine output formatting
    /// * determine target command to run and invoke it
    /// * report any resulting errors
    /// * return appropriate exit code
    pub fn run(self) -> u8 {
        // The CLI arguments are parsed before considering inputs to ensure that help and usage can
        // be returned even if there is an error with the environment.
        let parsed = Cli::command()
            .version(self.version)
            .try_get_matches_from(self.args)
            .and_then(|matches| Cli::from_arg_matches(&matches));
        let cli = match parsed {
            Ok(cli) => cli,
            Err(error) => {
                let _ = error.print();

                // - `0` is returned for help and version
                // - `2` is returned for invalid or bad CLI usage
                return error.exit_code() as u8;
            }
        };

        let mut ui = Ui::new(if cli.json {
            OutputMode::Json
        } else {
            OutputMode::Compact
        });

        let result = self
            .inputs
            .and_then(|inputs| CommandHelper::create(inputs, cli.directory.as_deref()))
            .and_then(|helper| command::run(&mut ui, &helper, &cli.command));

        match result {
            Ok(()) => 0,
            Err(error) => {
                ui.report_error(&error);
                error.kind.exit_code()
            }
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the entry point reads the environment once"
)]
fn read_process_inputs() -> Result<ProcessInputs, CommandError> {
    let cwd = std::env::current_dir().map_err(|error| {
        CommandError::internal(format!("can't read the current folder: {error}"))
    })?;

    let strategy = etcetera::choose_base_strategy()
        .map_err(|error| CommandError::internal(error.to_string()))?;

    Ok(ProcessInputs {
        env: std::env::vars_os().collect(),
        cwd,
        data_dir: strategy.data_dir(),
    })
}
