use std::fs;
use std::path::Path;

use crate::domain::{InstallationRecord, PackageRecord, Selector};
use crate::error::WsdkError;
use crate::infrastructure::{MutationLock, StateStore, WsdkPaths, extract_jdk_zip, verify_sha256};

use super::{InstallHookContext, InstallHookPhase, InstallHookRunner, PowerShellHookRunner};

pub trait Downloader {
    fn download(
        &self,
        url: &str,
        destination: &Path,
        progress: &dyn DownloadProgress,
    ) -> Result<(), WsdkError>;
}

pub trait DownloadProgress {
    fn started(&self, total: Option<u64>);
    fn advanced(&self, downloaded: u64, total: Option<u64>);
}

pub trait InstallProgress: DownloadProgress {
    fn verifying(&self);
    fn extracting(&self);
    fn completed(&self);
}

pub struct NoDownloadProgress;

impl DownloadProgress for NoDownloadProgress {
    fn started(&self, _total: Option<u64>) {}
    fn advanced(&self, _downloaded: u64, _total: Option<u64>) {}
}

pub struct NoInstallProgress;

impl DownloadProgress for NoInstallProgress {
    fn started(&self, _total: Option<u64>) {}
    fn advanced(&self, _downloaded: u64, _total: Option<u64>) {}
}

impl InstallProgress for NoInstallProgress {
    fn verifying(&self) {}
    fn extracting(&self) {}
    fn completed(&self) {}
}

pub trait DefaultController {
    fn current_default(&self) -> Result<Option<Selector>, WsdkError>;
    fn set_default(&self, selector: &Selector, java_home: &Path) -> Result<(), WsdkError>;
}

#[derive(Clone, Debug)]
pub struct InstallOutcome {
    pub record: InstallationRecord,
    pub already_installed: bool,
    pub became_default: bool,
    pub hook_warnings: Vec<String>,
}

pub struct InstallService<'a, D, C, H = PowerShellHookRunner> {
    paths: WsdkPaths,
    downloader: &'a D,
    defaults: &'a C,
    hooks: H,
}

impl<'a, D: Downloader, C: DefaultController> InstallService<'a, D, C, PowerShellHookRunner> {
    pub fn new(paths: WsdkPaths, downloader: &'a D, defaults: &'a C) -> Self {
        Self {
            paths,
            downloader,
            defaults,
            hooks: PowerShellHookRunner,
        }
    }
}

impl<'a, D: Downloader, C: DefaultController, H: InstallHookRunner> InstallService<'a, D, C, H> {
    pub fn with_hook_runner(
        paths: WsdkPaths,
        downloader: &'a D,
        defaults: &'a C,
        hooks: H,
    ) -> Self {
        Self {
            paths,
            downloader,
            defaults,
            hooks,
        }
    }

    pub fn install(
        &self,
        selector: &Selector,
        packages: &[PackageRecord],
        progress: &dyn InstallProgress,
    ) -> Result<InstallOutcome, WsdkError> {
        self.paths.ensure_layout()?;
        let _lock = MutationLock::acquire(&self.paths)?;
        self.paths.cleanup_stale_artifacts()?;
        let store = StateStore::new(self.paths.clone());
        let mut records = store.load()?;
        if let Some(record) = records.iter().find(|record| &record.selector == selector) {
            store.validate_healthy(record)?;
            return Ok(InstallOutcome {
                record: record.clone(),
                already_installed: true,
                became_default: false,
                hook_warnings: Vec::new(),
            });
        }

        let package = packages
            .iter()
            .find(|package| {
                package.distribution == selector.distribution()
                    && package.java_major == selector.major()
            })
            .ok_or_else(|| {
                WsdkError::UnsupportedPackage(format!(
                    "No supported stable Windows x64 JDK package is available for {selector}"
                ))
            })?;
        if let Some(size) = package.archive_size {
            let available = fs2::available_space(self.paths.root()).map_err(|error| {
                WsdkError::Access(format!("Cannot determine available disk space: {error}"))
            })?;
            if available < size {
                return Err(WsdkError::Access(format!(
                    "Not enough disk space to install {selector}: need {size} bytes"
                )));
            }
        }

        let unique = unique_suffix();
        let partial = self
            .paths
            .tmp()
            .join(format!("download-{selector}-{unique}.partial"));
        let staging = self
            .paths
            .tmp()
            .join(format!("install-{selector}-{unique}.staging"));
        let final_slot = self.paths.candidate(selector);
        if final_slot.exists() {
            return Err(WsdkError::Corruption(format!(
                "Candidate directory exists without a valid state record: {}",
                final_slot.display()
            )));
        }

        let result = (|| {
            let hook_context = InstallHookContext {
                paths: &self.paths,
                selector,
                resolved_version: &package.resolved_version,
                install_home: &final_slot,
            };
            let mut hook_warnings = self
                .hooks
                .run(InstallHookPhase::PreInstall, &hook_context)
                .into_iter()
                .collect::<Vec<_>>();
            self.downloader
                .download(&package.download_url, &partial, progress)?;
            if let Some(expected) = package.archive_size {
                let actual = fs::metadata(&partial).map_err(access_error)?.len();
                if actual != expected {
                    return Err(WsdkError::Download(format!(
                        "Downloaded archive length mismatch: expected {expected}, received {actual}"
                    )));
                }
            }
            progress.verifying();
            verify_sha256(&partial, &package.sha256)?;
            progress.extracting();
            let relative_home = package.java_home_relative_path.to_string_lossy();
            let staged_home = extract_jdk_zip(
                &partial,
                &staging,
                package.archive_root_prefix.as_deref(),
                &relative_home,
            )?;
            fs::rename(&staged_home, &final_slot).map_err(access_error)?;

            let record = InstallationRecord {
                sdk: "java".to_owned(),
                selector: selector.clone(),
                resolved_version: package.resolved_version.clone(),
                java_home: final_slot.clone(),
                source_url: package.download_url.clone(),
                sha256: package.sha256.clone(),
                installed_at: time::OffsetDateTime::now_utc()
                    .format(&time::format_description::well_known::Rfc3339)
                    .map_err(|error| WsdkError::Internal(error.to_string()))?,
            };
            let previous_records = records.clone();
            records.push(record.clone());
            if let Err(error) = store.replace(&records) {
                let _ = fs::remove_dir_all(&final_slot);
                return Err(error);
            }

            let became_default = self.defaults.current_default()?.is_none();
            if became_default {
                if let Err(error) = self.defaults.set_default(selector, &final_slot) {
                    let _ = store.replace(&previous_records);
                    let _ = fs::remove_dir_all(&final_slot);
                    return Err(error);
                }
            }
            let outcome = InstallOutcome {
                record,
                already_installed: false,
                became_default,
                hook_warnings: {
                    hook_warnings
                        .extend(self.hooks.run(InstallHookPhase::PostInstall, &hook_context));
                    hook_warnings
                },
            };
            progress.completed();
            Ok(outcome)
        })();

        let _ = remove_if_exists(&partial);
        let _ = remove_if_exists(&staging);
        result
    }
}

fn unique_suffix() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default()
}

fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn access_error(error: std::io::Error) -> WsdkError {
    WsdkError::Access(error.to_string())
}
