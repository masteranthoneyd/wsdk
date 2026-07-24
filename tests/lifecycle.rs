use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use tempfile::TempDir;
use wsdk::application::{
    DefaultController, ListStatus, SessionSelection, current, list, uninstall, use_selector,
};
use wsdk::domain::{InstallationRecord, JavaVersion, PackageRecord, Selector};
use wsdk::error::WsdkError;
use wsdk::infrastructure::{StateStore, WsdkPaths};

#[derive(Default)]
struct FakeDefault(RefCell<Option<Selector>>);

impl DefaultController for FakeDefault {
    fn current_default(&self) -> Result<Option<Selector>, WsdkError> {
        Ok(self.0.borrow().clone())
    }

    fn set_default(&self, selector: &Selector, _java_home: &Path) -> Result<(), WsdkError> {
        self.0.replace(Some(selector.clone()));
        Ok(())
    }
}

fn install(paths: &WsdkPaths, selector: &str, version: &str) -> InstallationRecord {
    paths.ensure_layout().unwrap();
    let selector = Selector::from_str(selector).unwrap();
    let home = paths.candidate(&selector);
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::write(home.join("bin/java.exe"), []).unwrap();
    fs::write(home.join("bin/javac.exe"), []).unwrap();
    InstallationRecord {
        sdk: "java".to_owned(),
        selector,
        resolved_version: JavaVersion::from_str(version).unwrap(),
        java_home: home,
        source_url: "https://example.invalid/jdk.zip".to_owned(),
        sha256: "a".repeat(64),
        installed_at: "2026-07-23T10:00:00Z".to_owned(),
    }
}

fn package(selector: &str, version: &str) -> PackageRecord {
    let selector = Selector::from_str(selector).unwrap();
    PackageRecord {
        distribution: selector.distribution(),
        distribution_name: selector.distribution().display_name().to_owned(),
        java_major: selector.major(),
        resolved_version: JavaVersion::from_str(version).unwrap(),
        os: "windows".to_owned(),
        architecture: "x86_64".to_owned(),
        archive_type: "zip".to_owned(),
        download_url: "https://example.invalid/jdk.zip".to_owned(),
        sha256: "a".repeat(64),
        archive_size: None,
        archive_root_prefix: None,
        java_home_relative_path: "".into(),
        install_folder_name: selector.to_string(),
        preview: false,
    }
}

#[test]
fn use_is_local_and_returns_concrete_home_without_changing_default() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let record = install(&paths, "microsoft-17", "17.0.12+7");
    StateStore::new(paths.clone())
        .replace(std::slice::from_ref(&record))
        .unwrap();
    let defaults = FakeDefault(RefCell::new(Some(
        Selector::from_str("temurin-21").unwrap(),
    )));

    let delta = use_selector(&paths, &record.selector, r"C:\Windows\System32", &defaults).unwrap();
    assert_eq!(delta.set["JAVA_HOME"], record.java_home.to_string_lossy());
    assert_eq!(
        defaults.current_default().unwrap().unwrap().to_string(),
        "temurin-21"
    );
}

#[test]
fn current_distinguishes_concrete_current_external_and_none() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let record = install(&paths, "temurin-21", "21.0.8+9");
    StateStore::new(paths.clone())
        .replace(std::slice::from_ref(&record))
        .unwrap();
    let defaults = FakeDefault(RefCell::new(Some(record.selector.clone())));

    assert!(matches!(
        current(&paths, Some(&record.java_home), &defaults)
            .unwrap()
            .session,
        SessionSelection::Managed(_)
    ));
    assert!(matches!(
        current(&paths, Some(Path::new(r"C:\External\jdk")), &defaults)
            .unwrap()
            .session,
        SessionSelection::External
    ));
    assert!(matches!(
        current(&paths, None, &defaults).unwrap().session,
        SessionSelection::None
    ));
}

#[test]
fn uninstall_refuses_default_and_successfully_removes_other_installation() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let default = install(&paths, "temurin-21", "21.0.8+9");
    let other = install(&paths, "microsoft-17", "17.0.12+7");
    StateStore::new(paths.clone())
        .replace(&[default.clone(), other.clone()])
        .unwrap();
    let defaults = FakeDefault(RefCell::new(Some(default.selector.clone())));

    assert_eq!(
        uninstall(&paths, &default.selector, &defaults)
            .unwrap_err()
            .exit_code(),
        22
    );
    uninstall(&paths, &other.selector, &defaults).unwrap();
    assert!(!other.java_home.exists());
    assert_eq!(StateStore::new(paths).load().unwrap(), vec![default]);
}

#[test]
fn list_combines_available_installed_and_default_status() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let default = install(&paths, "temurin-21", "21.0.8+9");
    let installed = install(&paths, "graalvm-community-21", "21.0.7+8");
    StateStore::new(paths.clone())
        .replace(&[default.clone(), installed])
        .unwrap();
    let rows = list(
        &paths,
        &[
            package("temurin-21", "21.0.10+1"),
            package("microsoft-17", "17.0.12+7"),
            package("graalvm-community-21", "21.0.8+9"),
        ],
        Some(&default.selector),
    )
    .unwrap();
    assert_eq!(rows[0].selector.to_string(), "graalvm-community-21");
    assert_eq!(rows[0].status, ListStatus::Installed);
    assert_eq!(rows[0].resolved_version.to_string(), "21.0.7+8");
    assert_eq!(rows[1].selector.to_string(), "microsoft-17");
    assert_eq!(rows[1].status, ListStatus::Available);
    assert_eq!(rows[1].resolved_version.to_string(), "17.0.12+7");
    assert_eq!(rows[2].selector.to_string(), "temurin-21");
    assert_eq!(rows[2].status, ListStatus::InstalledDefault);
    assert_eq!(rows[2].resolved_version.to_string(), "21.0.8+9");
}

#[test]
fn lifecycle_commands_reject_missing_or_unhealthy_installations() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let defaults = FakeDefault::default();
    let selector = Selector::from_str("temurin-21").unwrap();
    assert_eq!(
        use_selector(&paths, &selector, "", &defaults)
            .unwrap_err()
            .exit_code(),
        21
    );
}

#[test]
#[cfg(windows)]
fn locked_file_uninstall_failure_preserves_state_record() {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;

    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let record = install(&paths, "temurin-21", "21.0.8+9");
    StateStore::new(paths.clone())
        .replace(std::slice::from_ref(&record))
        .unwrap();
    let defaults = FakeDefault::default();
    let _locked = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(record.java_home.join("bin/java.exe"))
        .unwrap();

    assert!(uninstall(&paths, &record.selector, &defaults).is_err());
    assert_eq!(StateStore::new(paths).load().unwrap(), vec![record]);
}
