use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::domain::{JavaVersion, Selector};
use crate::infrastructure::WsdkPaths;

const HOOK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InstallHookPhase {
    PreInstall,
    PostInstall,
}

impl InstallHookPhase {
    fn file_name(self) -> &'static str {
        match self {
            Self::PreInstall => "pre-install.ps1",
            Self::PostInstall => "post-install.ps1",
        }
    }

    fn environment_value(self) -> &'static str {
        match self {
            Self::PreInstall => "pre-install",
            Self::PostInstall => "post-install",
        }
    }
}

pub struct InstallHookContext<'a> {
    pub paths: &'a WsdkPaths,
    pub selector: &'a Selector,
    pub resolved_version: &'a JavaVersion,
    pub install_home: &'a Path,
}

pub trait InstallHookRunner {
    fn run(&self, phase: InstallHookPhase, context: &InstallHookContext<'_>) -> Option<String>;
}

impl<T: InstallHookRunner + ?Sized> InstallHookRunner for &T {
    fn run(&self, phase: InstallHookPhase, context: &InstallHookContext<'_>) -> Option<String> {
        (*self).run(phase, context)
    }
}

#[derive(Default)]
pub struct PowerShellHookRunner;

impl InstallHookRunner for PowerShellHookRunner {
    fn run(&self, phase: InstallHookPhase, context: &InstallHookContext<'_>) -> Option<String> {
        let script = context.paths.java_hooks().join(phase.file_name());
        if !script.is_file() {
            return None;
        }

        run_script(&script, phase, context).err().map(|reason| {
            format!(
                "Hook {} failed: {reason}; installation will continue",
                script.display()
            )
        })
    }
}

fn run_script(
    script: &Path,
    phase: InstallHookPhase,
    context: &InstallHookContext<'_>,
) -> Result<(), String> {
    let working_directory = script
        .parent()
        .ok_or_else(|| "hook script has no parent directory".to_owned())?;
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script)
        .current_dir(working_directory)
        .env("WSDK_ROOT", context.paths.root())
        .env("WSDK_SDK", "java")
        .env("WSDK_SELECTOR", context.selector.to_string())
        .env(
            "WSDK_RESOLVED_VERSION",
            context.resolved_version.to_string(),
        )
        .env("WSDK_INSTALL_HOME", context.install_home)
        .env("WSDK_HOOK_PHASE", phase.environment_value())
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("cannot start Windows PowerShell: {error}"))?;

    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(match status.code() {
                    Some(code) => format!("exited with code {code}"),
                    None => "terminated without an exit code".to_owned(),
                });
            }
            Ok(None) if started.elapsed() < HOOK_TIMEOUT => thread::sleep(POLL_INTERVAL),
            Ok(None) => {
                if !terminate_process_tree(child.id()) {
                    let _ = child.kill();
                }
                let _ = child.wait();
                return Err("timed out after 5 minutes".to_owned());
            }
            Err(error) => return Err(format!("cannot wait for PowerShell: {error}")),
        }
    }
}

fn terminate_process_tree(process_id: u32) -> bool {
    let status = Command::new("taskkill.exe")
        .args(["/PID", &process_id.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    matches!(status, Ok(status) if status.success())
}
