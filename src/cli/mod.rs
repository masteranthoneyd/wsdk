use std::io::Write;
use std::str::FromStr;

use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand};

use crate::application::{
    InstallService, ListStatus, SessionSelection, current, list, set_default, uninstall,
    use_selector,
};
use crate::domain::Selector;
use crate::error::WsdkError;
use crate::infrastructure::{
    HttpDownloader, HttpFeedFetcher, JunctionController, MetadataService, MetadataSource, WsdkPaths,
};
use crate::provider::jetbrains::FEED_URL;

#[derive(Debug, Parser)]
#[command(
    name = "wsdk",
    about = "Native Windows SDK version manager",
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    List(SdkOnly),
    Install(SelectorArgs),
    Use(EnvironmentArgs),
    Default(EnvironmentArgs),
    Current(SdkOnly),
    Uninstall(SelectorArgs),
    Version,
    Help,
}

#[derive(Debug, Args)]
struct SdkOnly {
    sdk: String,
}

#[derive(Debug, Args)]
struct SelectorArgs {
    sdk: String,
    selector: String,
}

#[derive(Debug, Args)]
struct EnvironmentArgs {
    sdk: String,
    selector: String,
    #[arg(long, hide = true)]
    env_json: bool,
}

pub fn run<I, S>(args: I, stdout: &mut dyn Write) -> Result<(), WsdkError>
where
    I: IntoIterator<Item = S>,
    S: Into<std::ffi::OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) if error.kind() == ErrorKind::DisplayHelp => {
            let rendered = error.render().to_string();
            stdout
                .write_all(rendered.as_bytes())
                .map_err(|write_error| WsdkError::Internal(write_error.to_string()))?;
            return Ok(());
        }
        Err(error) => {
            return Err(WsdkError::InvalidInput(normalize_clap_error(
                error.to_string(),
            )));
        }
    };

    match cli.command {
        Command::Version => write_line(stdout, format_args!("wsdk {}", env!("CARGO_PKG_VERSION"))),
        Command::Help => write_help(stdout),
        Command::List(args) => {
            validate_sdk(&args.sdk)?;
            let paths = initialized_paths()?;
            let metadata =
                MetadataService::new(paths.clone(), HttpFeedFetcher::new(FEED_URL)?).load()?;
            let defaults = JunctionController::new(paths.clone());
            let default = crate::application::DefaultController::current_default(&defaults)?;
            let rows = list(&paths, &metadata.packages, default.as_ref())?;
            writeln!(stdout, "Distribution        Java  Resolved version  Status")
                .map_err(io_error)?;
            for row in rows {
                let status = match row.status {
                    ListStatus::Available => "available",
                    ListStatus::Installed => "installed",
                    ListStatus::InstalledDefault => "installed, default",
                };
                writeln!(
                    stdout,
                    "{:<19} {:<5} {:<17} {}",
                    row.distribution.id(),
                    row.major,
                    row.resolved_version,
                    status
                )
                .map_err(io_error)?;
            }
            if metadata.source == MetadataSource::Cached {
                write_line(
                    stdout,
                    format_args!("Showing cached metadata (network unavailable)."),
                )?;
            }
            Ok(())
        }
        Command::Install(args) => {
            validate_sdk(&args.sdk)?;
            let selector = parse_selector(&args.selector)?;
            let paths = initialized_paths()?;
            let metadata =
                MetadataService::new(paths.clone(), HttpFeedFetcher::new(FEED_URL)?).load()?;
            let downloader = HttpDownloader::new()?;
            let defaults = JunctionController::new(paths.clone());
            let outcome = InstallService::new(paths, &downloader, &defaults)
                .install(&selector, &metadata.packages)?;
            if outcome.already_installed {
                write_line(
                    stdout,
                    format_args!("Java {selector} is already installed."),
                )
            } else if outcome.became_default {
                write_line(
                    stdout,
                    format_args!(
                        "Installed Java {selector} ({}); it is now the default.",
                        outcome.record.resolved_version
                    ),
                )
            } else {
                write_line(
                    stdout,
                    format_args!(
                        "Installed Java {selector} ({}).",
                        outcome.record.resolved_version
                    ),
                )
            }
        }
        Command::Use(args) => {
            validate_sdk(&args.sdk)?;
            let selector = parse_selector(&args.selector)?;
            let paths = initialized_paths()?;
            let defaults = JunctionController::new(paths.clone());
            let existing = std::env::var("PATH").unwrap_or_default();
            let delta = use_selector(&paths, &selector, &existing, &defaults)?;
            if args.env_json {
                serde_json::to_writer(&mut *stdout, &delta)
                    .map_err(|error| WsdkError::Internal(error.to_string()))?;
                write_line(stdout, format_args!(""))
            } else {
                write_line(
                    stdout,
                    format_args!("Using Java {selector} in this PowerShell session."),
                )
            }
        }
        Command::Default(args) => {
            validate_sdk(&args.sdk)?;
            let selector = parse_selector(&args.selector)?;
            let paths = initialized_paths()?;
            let defaults = JunctionController::new(paths.clone());
            let existing = std::env::var("PATH").unwrap_or_default();
            let delta = set_default(&paths, &selector, &existing, &defaults)?;
            if args.env_json {
                serde_json::to_writer(&mut *stdout, &delta)
                    .map_err(|error| WsdkError::Internal(error.to_string()))?;
                write_line(stdout, format_args!(""))
            } else {
                write_line(stdout, format_args!("Java {selector} is now the default."))?;
                write_line(
                    stdout,
                    format_args!("Already running applications may need to be restarted."),
                )
            }
        }
        Command::Current(args) => {
            validate_sdk(&args.sdk)?;
            let paths = initialized_paths()?;
            let defaults = JunctionController::new(paths.clone());
            let java_home = std::env::var_os("JAVA_HOME").map(std::path::PathBuf::from);
            let state = current(&paths, java_home.as_deref(), &defaults)?;
            match state.session {
                SessionSelection::Managed(record) => write_line(
                    stdout,
                    format_args!(
                        "Current session: {} ({})",
                        record.selector, record.resolved_version
                    ),
                )?,
                SessionSelection::External => {
                    write_line(stdout, format_args!("Current session: external"))?
                }
                SessionSelection::None => {
                    write_line(stdout, format_args!("Current session: none"))?
                }
            }
            match state.default {
                Some(record) => write_line(
                    stdout,
                    format_args!(
                        "Default:         {} ({})",
                        record.selector, record.resolved_version
                    ),
                ),
                None => write_line(stdout, format_args!("Default:         none")),
            }
        }
        Command::Uninstall(args) => {
            validate_sdk(&args.sdk)?;
            let selector = parse_selector(&args.selector)?;
            let paths = initialized_paths()?;
            let defaults = JunctionController::new(paths.clone());
            uninstall(&paths, &selector, &defaults)?;
            write_line(stdout, format_args!("Uninstalled Java {selector}."))
        }
    }
}

fn initialized_paths() -> Result<WsdkPaths, WsdkError> {
    let paths = WsdkPaths::for_current_user()?;
    paths.ensure_layout()?;
    Ok(paths)
}

fn validate_sdk(sdk: &str) -> Result<(), WsdkError> {
    if sdk.eq_ignore_ascii_case("java") {
        Ok(())
    } else {
        Err(WsdkError::InvalidInput(format!(
            "wsdk V1 only supports java, not {sdk}"
        )))
    }
}

fn parse_selector(value: &str) -> Result<Selector, WsdkError> {
    match Selector::from_str(value) {
        Ok(selector) => Ok(selector),
        Err(_) => match value.rsplit_once('-') {
            Some((distribution, major))
                if !distribution.is_empty()
                    && major.parse::<u32>().is_ok_and(|major| major > 0) =>
            {
                Err(WsdkError::UnsupportedPackage(format!(
                    "Unsupported Java distribution '{distribution}'"
                )))
            }
            _ => Err(WsdkError::InvalidInput(format!(
                "Invalid Java selector '{value}'. Expected <distribution-id>-<positive-java-major>"
            ))),
        },
    }
}

fn write_help(stdout: &mut dyn Write) -> Result<(), WsdkError> {
    let mut help = Vec::new();
    Cli::command()
        .write_long_help(&mut help)
        .map_err(io_error)?;
    stdout.write_all(&help).map_err(io_error)
}

fn write_line(stdout: &mut dyn Write, args: std::fmt::Arguments<'_>) -> Result<(), WsdkError> {
    stdout.write_fmt(args).map_err(io_error)?;
    stdout.write_all(b"\n").map_err(io_error)
}

fn io_error(error: std::io::Error) -> WsdkError {
    WsdkError::Internal(error.to_string())
}

fn normalize_clap_error(message: String) -> String {
    message.replace("unrecognized subcommand", "unknown command")
}
