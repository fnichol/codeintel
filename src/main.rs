use std::process::ExitCode;

use codeintel::cli::CliRunner;

fn main() -> ExitCode {
    CliRunner::init()
        .version(env!("CARGO_PKG_VERSION"))
        .run()
        .into()
}
