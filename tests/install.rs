use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::Write;
use std::str::FromStr;

use sha2::{Digest, Sha256};
use tempfile::TempDir;
use wsdk::application::{
    DefaultController, DownloadProgress, Downloader, InstallHookContext, InstallHookPhase,
    InstallHookRunner, InstallProgress, InstallService, NoInstallProgress,
};
use wsdk::domain::{Distribution, JavaVersion, PackageRecord, Selector};
use wsdk::error::WsdkError;
use wsdk::infrastructure::{StateStore, WsdkPaths};
use zip::write::SimpleFileOptions;

struct CopyDownloader {
    source: std::path::PathBuf,
    calls: Cell<u32>,
}

#[derive(Default)]
struct RecordingInstallProgress {
    events: RefCell<Vec<InstallEvent>>,
}

#[derive(Debug, PartialEq)]
enum InstallEvent {
    DownloadStarted(Option<u64>),
    Advanced(u64, Option<u64>),
    Verifying,
    Extracting,
    Completed,
}

impl DownloadProgress for RecordingInstallProgress {
    fn started(&self, total: Option<u64>) {
        self.events
            .borrow_mut()
            .push(InstallEvent::DownloadStarted(total));
    }

    fn advanced(&self, downloaded: u64, total: Option<u64>) {
        self.events
            .borrow_mut()
            .push(InstallEvent::Advanced(downloaded, total));
    }
}

impl InstallProgress for RecordingInstallProgress {
    fn verifying(&self) {
        self.events.borrow_mut().push(InstallEvent::Verifying);
    }

    fn extracting(&self) {
        self.events.borrow_mut().push(InstallEvent::Extracting);
    }

    fn completed(&self) {
        self.events.borrow_mut().push(InstallEvent::Completed);
    }
}

impl Downloader for CopyDownloader {
    fn download(
        &self,
        _url: &str,
        destination: &std::path::Path,
        progress: &dyn DownloadProgress,
    ) -> Result<(), WsdkError> {
        self.calls.set(self.calls.get() + 1);
        let downloaded = fs::copy(&self.source, destination).unwrap();
        let response_total = Some(downloaded + 17);
        progress.started(response_total);
        progress.advanced(downloaded, response_total);
        Ok(())
    }
}

#[derive(Default)]
struct FakeDefault {
    current: RefCell<Option<Selector>>,
    fail: Cell<bool>,
}

#[derive(Default)]
struct RecordingHookRunner {
    calls: RefCell<Vec<(InstallHookPhase, bool)>>,
    warnings: RefCell<Vec<String>>,
}

impl InstallHookRunner for RecordingHookRunner {
    fn run(&self, phase: InstallHookPhase, context: &InstallHookContext<'_>) -> Option<String> {
        self.calls
            .borrow_mut()
            .push((phase, context.install_home.exists()));
        self.warnings.borrow_mut().pop()
    }
}

impl DefaultController for FakeDefault {
    fn current_default(&self) -> Result<Option<Selector>, WsdkError> {
        Ok(self.current.borrow().clone())
    }

    fn set_default(
        &self,
        selector: &Selector,
        _java_home: &std::path::Path,
    ) -> Result<(), WsdkError> {
        if self.fail.get() {
            return Err(WsdkError::Access("junction failure".to_owned()));
        }
        self.current.replace(Some(selector.clone()));
        Ok(())
    }
}

fn package(archive: &std::path::Path, sha256: String) -> PackageRecord {
    PackageRecord {
        distribution: Distribution::Temurin,
        distribution_name: "Eclipse Temurin".to_owned(),
        java_major: 21,
        resolved_version: JavaVersion::from_str("21.0.8+9").unwrap(),
        os: "windows".to_owned(),
        architecture: "x86_64".to_owned(),
        archive_type: "zip".to_owned(),
        download_url: format!(
            "https://example.invalid/{}",
            archive.file_name().unwrap().to_string_lossy()
        ),
        sha256,
        archive_size: Some(fs::metadata(archive).unwrap().len()),
        archive_root_prefix: Some("jdk-21".to_owned()),
        java_home_relative_path: "".into(),
        install_folder_name: "temurin-21".to_owned(),
        preview: false,
    }
}

fn create_jdk_zip(path: &std::path::Path) -> String {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    for (name, value) in [
        ("jdk-21/bin/java.exe", b"java".as_slice()),
        ("jdk-21/bin/javac.exe", b"javac".as_slice()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(value).unwrap();
    }
    zip.finish().unwrap();
    let bytes = fs::read(path).unwrap();
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn installs_to_final_slot_then_records_state_and_sets_first_default() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let progress = RecordingInstallProgress::default();
    let service = InstallService::new(paths.clone(), &downloader, &defaults);

    let outcome = service
        .install(
            &Selector::from_str("temurin-21").unwrap(),
            &[package(&archive, sha)],
            &progress,
        )
        .unwrap();

    assert!(outcome.became_default);
    assert!(
        paths
            .candidate(&outcome.record.selector)
            .join("bin/java.exe")
            .is_file()
    );
    assert_eq!(StateStore::new(paths).load().unwrap(), vec![outcome.record]);
    let archive_len = fs::metadata(&archive).unwrap().len();
    assert_eq!(
        *progress.events.borrow(),
        vec![
            InstallEvent::DownloadStarted(Some(archive_len + 17)),
            InstallEvent::Advanced(archive_len, Some(archive_len + 17)),
            InstallEvent::Verifying,
            InstallEvent::Extracting,
            InstallEvent::Completed,
        ]
    );
}

#[test]
fn missing_feed_size_still_uses_downloader_response_total() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let progress = RecordingInstallProgress::default();
    let mut record = package(&archive, "0".repeat(64));
    record.archive_size = None;

    let _ = InstallService::new(paths, &downloader, &defaults).install(
        &Selector::from_str("temurin-21").unwrap(),
        &[record],
        &progress,
    );

    let archive_len = fs::metadata(&archive).unwrap().len();
    assert_eq!(
        progress.events.borrow().first(),
        Some(&InstallEvent::DownloadStarted(Some(archive_len + 17)))
    );
}

#[test]
fn already_installed_selector_does_not_download_or_upgrade() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let service = InstallService::new(paths, &downloader, &defaults);
    let selector = Selector::from_str("temurin-21").unwrap();
    let first_progress = RecordingInstallProgress::default();
    service
        .install(
            &selector,
            &[package(&archive, sha.clone())],
            &first_progress,
        )
        .unwrap();
    let second_progress = RecordingInstallProgress::default();
    let outcome = service
        .install(&selector, &[package(&archive, sha)], &second_progress)
        .unwrap();
    assert!(outcome.already_installed);
    assert_eq!(downloader.calls.get(), 1);
    assert!(second_progress.events.borrow().is_empty());
}

#[test]
fn runs_hooks_around_a_new_install_and_keeps_hook_failures_non_blocking() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let hooks = RecordingHookRunner {
        calls: RefCell::new(Vec::new()),
        warnings: RefCell::new(vec![
            "post hook failed".to_owned(),
            "pre hook failed".to_owned(),
        ]),
    };
    let selector = Selector::from_str("temurin-21").unwrap();

    let outcome = InstallService::with_hook_runner(paths.clone(), &downloader, &defaults, &hooks)
        .install(&selector, &[package(&archive, sha)], &NoInstallProgress)
        .unwrap();

    assert!(!outcome.already_installed);
    assert_eq!(
        outcome.hook_warnings,
        ["pre hook failed", "post hook failed"]
    );
    assert_eq!(
        *hooks.calls.borrow(),
        [
            (InstallHookPhase::PreInstall, false),
            (InstallHookPhase::PostInstall, true),
        ]
    );
    assert!(paths.candidate(&selector).join("bin/java.exe").is_file());
}

#[test]
fn already_installed_selector_skips_hooks() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let selector = Selector::from_str("temurin-21").unwrap();
    InstallService::new(paths.clone(), &downloader, &defaults)
        .install(
            &selector,
            &[package(&archive, sha.clone())],
            &NoInstallProgress,
        )
        .unwrap();
    let hooks = RecordingHookRunner::default();

    let outcome = InstallService::with_hook_runner(paths, &downloader, &defaults, &hooks)
        .install(&selector, &[package(&archive, sha)], &NoInstallProgress)
        .unwrap();

    assert!(outcome.already_installed);
    assert!(hooks.calls.borrow().is_empty());
}

#[test]
fn powershell_hooks_receive_install_context_and_failure_is_a_warning() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    fs::write(
        paths.java_hooks().join("pre-install.ps1"),
        r#""$env:WSDK_HOOK_PHASE|$env:WSDK_SDK|$env:WSDK_SELECTOR|$env:WSDK_RESOLVED_VERSION|$([IO.Directory]::Exists($env:WSDK_INSTALL_HOME))" | Out-File "$env:WSDK_ROOT\pre-hook.txt" -Encoding ascii"#,
    )
    .unwrap();
    fs::write(
        paths.java_hooks().join("post-install.ps1"),
        r#""$env:WSDK_HOOK_PHASE|$env:WSDK_SDK|$env:WSDK_SELECTOR|$env:WSDK_RESOLVED_VERSION|$([IO.Directory]::Exists($env:WSDK_INSTALL_HOME))" | Out-File "$env:WSDK_ROOT\post-hook.txt" -Encoding ascii
exit 7"#,
    )
    .unwrap();
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();

    let outcome = InstallService::new(paths.clone(), &downloader, &defaults)
        .install(
            &Selector::from_str("temurin-21").unwrap(),
            &[package(&archive, sha)],
            &NoInstallProgress,
        )
        .unwrap();

    assert_eq!(
        fs::read_to_string(paths.root().join("pre-hook.txt"))
            .unwrap()
            .trim(),
        "pre-install|java|temurin-21|21.0.8+9|False"
    );
    assert_eq!(
        fs::read_to_string(paths.root().join("post-hook.txt"))
            .unwrap()
            .trim(),
        "post-install|java|temurin-21|21.0.8+9|True"
    );
    assert_eq!(outcome.hook_warnings.len(), 1);
    assert!(outcome.hook_warnings[0].contains("exited with code 7"));
    assert!(outcome.record.java_home.join("bin/java.exe").is_file());
}

#[test]
fn checksum_failure_leaves_no_final_directory_or_state() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let selector = Selector::from_str("temurin-21").unwrap();
    let progress = RecordingInstallProgress::default();
    assert!(
        InstallService::new(paths.clone(), &downloader, &defaults)
            .install(&selector, &[package(&archive, "0".repeat(64))], &progress,)
            .is_err()
    );
    assert!(!progress.events.borrow().contains(&InstallEvent::Completed));
    assert!(!paths.candidate(&selector).exists());
    assert!(StateStore::new(paths).load().unwrap().is_empty());
}

#[test]
fn second_install_does_not_change_existing_default() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault {
        current: RefCell::new(Some(Selector::from_str("microsoft-17").unwrap())),
        fail: Cell::new(false),
    };
    let outcome = InstallService::new(paths, &downloader, &defaults)
        .install(
            &Selector::from_str("temurin-21").unwrap(),
            &[package(&archive, sha)],
            &NoInstallProgress,
        )
        .unwrap();
    assert!(!outcome.became_default);
    assert_eq!(
        defaults.current.borrow().as_ref().unwrap().to_string(),
        "microsoft-17"
    );
}

#[test]
fn unsupported_selector_is_actionable_and_does_not_download() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault::default();
    let error = InstallService::new(paths, &downloader, &defaults)
        .install(
            &Selector::from_str("temurin-17").unwrap(),
            &[package(&archive, sha)],
            &NoInstallProgress,
        )
        .unwrap_err();
    assert_eq!(error.exit_code(), 3);
    assert_eq!(downloader.calls.get(), 0);
}

#[test]
fn first_default_failure_rolls_back_state_and_final_directory() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("source.zip");
    let sha = create_jdk_zip(&archive);
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let downloader = CopyDownloader {
        source: archive.clone(),
        calls: Cell::new(0),
    };
    let defaults = FakeDefault {
        current: RefCell::new(None),
        fail: Cell::new(true),
    };
    let selector = Selector::from_str("temurin-21").unwrap();
    assert!(
        InstallService::new(paths.clone(), &downloader, &defaults)
            .install(&selector, &[package(&archive, sha)], &NoInstallProgress,)
            .is_err()
    );
    assert!(!paths.candidate(&selector).exists());
    assert!(StateStore::new(paths).load().unwrap().is_empty());
}
