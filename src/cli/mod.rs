use clap::{CommandFactory, Parser, Subcommand};
use std::io::Write;

use crate::error::WsdkError;

#[derive(Debug, Parser)]
#[command(
    name = "wsdk",
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    List,
    Install,
    Use,
    Default,
    Current,
    Uninstall,
    Version,
    Help,
}

pub fn run<I, S>(args: I, stdout: &mut dyn Write) -> Result<(), WsdkError>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString> + Clone,
{
    let cli = Cli::try_parse_from(args)
        .map_err(|error| WsdkError::InvalidInput(normalize_clap_error(error.to_string())))?;

    match cli.command {
        Command::Version => writeln!(stdout, "wsdk {}", env!("CARGO_PKG_VERSION")),
        Command::Help => {
            let mut help = Vec::new();
            Cli::command()
                .write_long_help(&mut help)
                .map_err(|error| WsdkError::Internal(error.to_string()))?;
            stdout.write_all(&help)
        }
        _ => Ok(()),
    }
    .map_err(|error| WsdkError::Internal(error.to_string()))
}

fn normalize_clap_error(message: String) -> String {
    message.replace("unrecognized subcommand", "unknown command")
}
