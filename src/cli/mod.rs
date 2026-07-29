use std::fmt::Write as _;
use std::io::Write;
use std::str::FromStr;

use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand};
use indicatif::ProgressDrawTarget;

use crate::application::maven;
use crate::application::{
    InstallService, ListRow, ListStatus, SessionSelection, current, list, set_default, uninstall,
    use_selector,
};
use crate::domain::Selector;
use crate::error::WsdkError;
use crate::infrastructure::FeedFetcher;
use crate::infrastructure::{
    HttpDownloader, HttpFeedFetcher, JunctionController, MetadataService, MetadataSource, WsdkPaths,
};
use crate::provider::jetbrains::FEED_URL;

mod progress;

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
    Current(CurrentArgs),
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

#[derive(Debug, Args)]
struct CurrentArgs {
    sdk: String,
    #[arg(long, hide = true)]
    env_json: bool,
}

pub fn run<I, S>(
    args: I,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
    progress_draw_target: Option<ProgressDrawTarget>,
) -> Result<(), WsdkError>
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
            if args.sdk.eq_ignore_ascii_case("maven") {
                let paths = initialized_paths()?;
                let (packages, cached) = maven::load_metadata(&paths)?;
                let defaults = JunctionController::new(paths.clone());
                let rows = maven::list(&paths, &packages, &defaults)?;
                stdout
                    .write_all(render_maven_list(&rows).as_bytes())
                    .map_err(io_error)?;
                if cached {
                    write_line(
                        stderr,
                        format_args!("Showing cached Maven metadata (network unavailable)."),
                    )?;
                }
                return Ok(());
            }
            validate_sdk(&args.sdk)?;
            let paths = initialized_paths()?;
            let metadata =
                MetadataService::new(paths.clone(), HttpFeedFetcher::new(FEED_URL)?).load()?;
            let defaults = JunctionController::new(paths.clone());
            let default = crate::application::DefaultController::current_default(&defaults)?;
            let rows = list(&paths, &metadata.packages, default.as_ref())?;
            stdout
                .write_all(render_list(&rows).as_bytes())
                .map_err(io_error)?;
            if metadata.source == MetadataSource::Cached {
                write_line(
                    stderr,
                    format_args!("Showing cached metadata (network unavailable)."),
                )?;
            }
            Ok(())
        }
        Command::Install(args) => {
            if args.sdk.eq_ignore_ascii_case("maven") {
                let selector = maven::parse_selector(&args.selector)?;
                let paths = initialized_paths()?;
                let progress = progress::CliInstallProgress::new(
                    &format!("Maven {selector}"),
                    stderr,
                    progress_draw_target,
                );
                progress.resolving();
                let (packages, cached) = maven::load_metadata(&paths)?;
                if cached {
                    progress.cached_metadata_notice();
                }
                let package = packages
                    .into_iter()
                    .find(|p| p.selector == selector)
                    .ok_or_else(|| {
                        WsdkError::UnsupportedPackage(format!(
                            "No stable Maven release is available for {selector}"
                        ))
                    })?;
                let checksum_text =
                    String::from_utf8(HttpFeedFetcher::new(&package.checksum_url)?.fetch()?)
                        .map_err(|_| {
                            WsdkError::Metadata("Maven checksum is not UTF-8".to_owned())
                        })?;
                let checksum = checksum_text
                    .split_whitespace()
                    .next()
                    .filter(|s| s.len() == 128 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .ok_or_else(|| {
                        WsdkError::Metadata(
                            "Maven Central returned an invalid SHA-512 checksum".to_owned(),
                        )
                    })?;
                let downloader = HttpDownloader::new()?;
                let defaults = JunctionController::new(paths.clone());
                let (record, already, became_default) = maven::install(
                    &paths,
                    &package,
                    checksum,
                    &downloader,
                    &progress,
                    &defaults,
                )?;
                drop(progress);
                return if already {
                    write_line(
                        stdout,
                        format_args!("Maven {selector} is already installed."),
                    )
                } else if became_default {
                    write_line(
                        stdout,
                        format_args!(
                            "Installed Maven {selector} ({}); it is now the default.",
                            record.version
                        ),
                    )
                } else {
                    write_line(
                        stdout,
                        format_args!("Installed Maven {selector} ({}).", record.version),
                    )
                };
            }
            validate_sdk(&args.sdk)?;
            let selector = parse_selector(&args.selector)?;
            let paths = initialized_paths()?;
            let progress = progress::CliInstallProgress::new(
                &selector.to_string(),
                stderr,
                progress_draw_target,
            );
            progress.resolving();
            let metadata =
                MetadataService::new(paths.clone(), HttpFeedFetcher::new(FEED_URL)?).load()?;
            if metadata.source == MetadataSource::Cached {
                progress.cached_metadata_notice();
            }
            let downloader = HttpDownloader::new()?;
            let defaults = JunctionController::new(paths.clone());
            let outcome = InstallService::new(paths, &downloader, &defaults).install(
                &selector,
                &metadata.packages,
                &progress,
            )?;
            drop(progress);
            for warning in &outcome.hook_warnings {
                write_line(stderr, format_args!("warning: {warning}"))?;
            }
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
            if args.sdk.eq_ignore_ascii_case("maven") {
                let selector = maven::parse_selector(&args.selector)?;
                let paths = initialized_paths()?;
                let record = maven::record(&paths, &selector)?;
                let delta = crate::infrastructure::EnvironmentDelta::maven(
                    record.home.clone(),
                    crate::infrastructure::build_maven_path(
                        &std::env::var("PATH").unwrap_or_default(),
                        &paths.maven_candidates(),
                        &record.home.join("bin"),
                    )?,
                );
                if args.env_json {
                    serde_json::to_writer(&mut *stdout, &delta)
                        .map_err(|e| WsdkError::Internal(e.to_string()))?;
                    return write_line(stdout, format_args!(""));
                }
                return write_line(
                    stdout,
                    format_args!("Using Maven {selector} in this PowerShell session."),
                );
            }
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
            if args.sdk.eq_ignore_ascii_case("maven") {
                let selector = maven::parse_selector(&args.selector)?;
                let paths = initialized_paths()?;
                let defaults = JunctionController::new(paths.clone());
                let record = maven::record(&paths, &selector)?;
                defaults.set_maven_default(&selector, &record.home)?;
                let delta = crate::infrastructure::EnvironmentDelta::maven(
                    paths.maven_current().clone(),
                    crate::infrastructure::build_maven_path(
                        &std::env::var("PATH").unwrap_or_default(),
                        &paths.maven_candidates(),
                        &paths.maven_current().join("bin"),
                    )?,
                );
                if args.env_json {
                    serde_json::to_writer(&mut *stdout, &delta)
                        .map_err(|e| WsdkError::Internal(e.to_string()))?;
                    return write_line(stdout, format_args!(""));
                }
                return write_line(stdout, format_args!("Maven {selector} is now the default."));
            }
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
            if args.sdk.eq_ignore_ascii_case("maven") {
                let paths = initialized_paths()?;
                let defaults = JunctionController::new(paths.clone());
                let default = defaults.current_maven_default()?;
                if args.env_json {
                    let selector = default.as_deref().ok_or_else(|| {
                        WsdkError::NotInstalled(
                            "No default Maven installation is configured.".to_owned(),
                        )
                    })?;
                    maven::record(&paths, selector)?;
                    let delta = crate::infrastructure::EnvironmentDelta::maven(
                        paths.maven_current().clone(),
                        crate::infrastructure::build_maven_path(
                            &std::env::var("PATH").unwrap_or_default(),
                            &paths.maven_candidates(),
                            &paths.maven_current().join("bin"),
                        )?,
                    );
                    serde_json::to_writer(&mut *stdout, &delta)
                        .map_err(|e| WsdkError::Internal(e.to_string()))?;
                    return write_line(stdout, format_args!(""));
                }
                let session = std::env::var_os("MAVEN_HOME").map(std::path::PathBuf::from);
                let current = session.and_then(|home| {
                    maven::load(&paths).ok().and_then(|rs| {
                        rs.into_iter()
                            .find(|r| r.home == home)
                            .map(|r| format!("{} ({})", r.selector, r.version))
                    })
                });
                write_line(
                    stdout,
                    format_args!(
                        "Current session: {}",
                        current.unwrap_or_else(|| "none".to_owned())
                    ),
                )?;
                return write_line(
                    stdout,
                    format_args!(
                        "Default:         {}",
                        default.unwrap_or_else(|| "none".to_owned())
                    ),
                );
            }
            if args.env_json {
                return Err(WsdkError::InvalidInput(
                    "--env-json is only supported by current maven".to_owned(),
                ));
            }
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
            if args.sdk.eq_ignore_ascii_case("maven") {
                let selector = maven::parse_selector(&args.selector)?;
                let paths = initialized_paths()?;
                let defaults = JunctionController::new(paths.clone());
                maven::uninstall(&paths, &selector, &defaults)?;
                return write_line(stdout, format_args!("Uninstalled Maven {selector}."));
            }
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

fn render_list(rows: &[ListRow]) -> String {
    let rendered_rows = rows
        .iter()
        .map(|row| {
            let status = match row.status {
                ListStatus::Available => "available",
                ListStatus::Installed => "installed",
                ListStatus::InstalledDefault => "installed, default",
            };
            (
                row.selector.to_string(),
                row.resolved_version.to_string(),
                status,
            )
        })
        .collect::<Vec<_>>();
    let selector_width = rendered_rows
        .iter()
        .map(|(selector, _, _)| selector.len())
        .chain(std::iter::once("Selector".len()))
        .max()
        .unwrap();
    let version_width = rendered_rows
        .iter()
        .map(|(_, version, _)| version.len())
        .chain(std::iter::once("Version".len()))
        .max()
        .unwrap();

    let mut output = String::new();
    writeln!(
        output,
        "{:<selector_width$}  {:<version_width$}  Status",
        "Selector", "Version"
    )
    .unwrap();
    for (selector, version, status) in rendered_rows {
        writeln!(
            output,
            "{selector:<selector_width$}  {version:<version_width$}  {status}"
        )
        .unwrap();
    }
    output
}

fn render_maven_list(rows: &[maven::MavenRow]) -> String {
    let selector_width = rows
        .iter()
        .map(|r| r.selector.len())
        .chain(std::iter::once(8))
        .max()
        .unwrap();
    let version_width = rows
        .iter()
        .map(|r| r.version.len())
        .chain(std::iter::once(7))
        .max()
        .unwrap();
    let mut output = format!(
        "{:<selector_width$}  {:<version_width$}  Status\n",
        "Selector", "Version"
    );
    for row in rows {
        let status = if row.default {
            "installed, default"
        } else if row.installed {
            "installed"
        } else {
            "available"
        };
        let _ = writeln!(
            output,
            "{:<selector_width$}  {:<version_width$}  {status}",
            row.selector, row.version
        );
    }
    output
}

#[cfg(test)]
mod tests {
    use super::render_list;
    use crate::application::{ListRow, ListStatus};
    use crate::domain::{JavaVersion, Selector};

    #[test]
    fn render_list_uses_dynamic_three_column_layout() {
        let rows = vec![
            ListRow {
                selector: "graalvm-community-21".parse::<Selector>().unwrap(),
                resolved_version: "21.0.8+9".parse::<JavaVersion>().unwrap(),
                status: ListStatus::Available,
            },
            ListRow {
                selector: "microsoft-17".parse::<Selector>().unwrap(),
                resolved_version: "17.0.12+7".parse::<JavaVersion>().unwrap(),
                status: ListStatus::Installed,
            },
            ListRow {
                selector: "temurin-21".parse::<Selector>().unwrap(),
                resolved_version: "17.0.12+7".parse::<JavaVersion>().unwrap(),
                status: ListStatus::InstalledDefault,
            },
        ];

        let rendered = render_list(&rows);

        assert_eq!(
            rendered,
            concat!(
                "Selector              Version    Status\n",
                "graalvm-community-21  21.0.8+9   available\n",
                "microsoft-17          17.0.12+7  installed\n",
                "temurin-21            17.0.12+7  installed, default\n",
            )
        );
        assert!(!rendered.contains("Distribution"));
        assert!(!rendered.contains("Resolved version"));
    }
}
