//! Command matching and implementations.

pub mod doctor;

use super::{error::CommandError, helper::CommandHelper, output::Ui};

/// All possible subcommands for program.
#[derive(clap::Subcommand)]
pub enum Command {
    Doctor(doctor::DoctorArgs),
}

/// Run the subcommand.
pub fn run(ui: &mut Ui, helper: &CommandHelper, command: &Command) -> Result<(), CommandError> {
    match command {
        Command::Doctor(args) => doctor::cmd_doctor(ui, helper, args),
    }
}
