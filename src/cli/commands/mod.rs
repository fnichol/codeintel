//! One file per command, and the one place that picks between them.

pub mod doctor;

use super::{error::CommandError, helper::CommandHelper, output::Ui};

#[derive(clap::Subcommand)]
pub enum Command {
    Doctor(doctor::DoctorArgs),
}

pub fn run_command(
    ui: &mut Ui,
    helper: &CommandHelper,
    command: &Command,
) -> Result<(), CommandError> {
    match command {
        Command::Doctor(args) => doctor::cmd_doctor(ui, helper, args),
    }
}
