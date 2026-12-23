//! The command line: reads the process's inputs, runs a command, and prints the result.

pub mod commands;
pub mod error;
pub mod helper;
pub mod output;

use std::{ffi::OsString, path::PathBuf};

use clap::{CommandFactory, FromArgMatches, Parser};
use etcetera::BaseStrategy;

use crate::resolve::probe::Env;
use commands::{Command, run_command};
use error::CommandError;
use helper::CommandHelper;
use output::{OutputMode, Ui};

/// Code intelligence for coding agents, from the language servers you already use
#[derive(Parser)]
#[command(name = "codeintel")]
struct Cli {
    /// Print JSON
    #[arg(long, global = true)]
    json: bool,
    /// Work in the project at DIR
    #[arg(short = 'C', value_name = "DIR", global = true)]
    directory: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

/// What the process was started with. `CliRunner::init` is the only place that reads it.
pub struct ProcessInputs {
    pub env: Env,
    pub cwd: PathBuf,
    pub data_dir: PathBuf,
}

pub struct CliRunner {
    args: Vec<OsString>,
    inputs: Result<ProcessInputs, CommandError>,
    version: &'static str,
}

impl CliRunner {
    pub fn init() -> Self {
        Self {
            args: std::env::args_os().collect(),
            inputs: read_process_inputs(),
            version: "",
        }
    }

    pub fn version(self, version: &'static str) -> Self {
        Self { version, ..self }
    }

    /// Returns the process's exit code.
    pub fn run(self) -> u8 {
        // Parse before looking at `inputs`, so `--help` works even when they can't be read.
        let parsed = Cli::command()
            .version(self.version)
            .try_get_matches_from(self.args)
            .and_then(|matches| Cli::from_arg_matches(&matches));
        let cli = match parsed {
            Ok(cli) => cli,
            Err(error) => {
                let _ = error.print();
                return error.exit_code() as u8; // 0 for --help and --version, 2 for bad usage
            }
        };
        let mut ui = Ui::new(if cli.json {
            OutputMode::Json
        } else {
            OutputMode::Compact
        });
        let result = self
            .inputs
            .and_then(|inputs| CommandHelper::new(inputs, cli.directory.as_deref()))
            .and_then(|helper| run_command(&mut ui, &helper, &cli.command));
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
