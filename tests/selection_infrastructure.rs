use std::path::PathBuf;
use std::str::FromStr;

use tempfile::TempDir;
use wsdk::application::DefaultController;
use wsdk::domain::Selector;
use wsdk::infrastructure::{EnvironmentDelta, JunctionController, WsdkPaths, build_java_path};

#[test]
fn path_replacement_removes_only_managed_java_bins() {
    let root = PathBuf::from(r"C:\Users\user\.wsdk\candidates\java");
    let existing = [
        root.join(r"temurin-21\bin"),
        PathBuf::from(r"C:\Java\external\bin"),
        root.join(r"current\bin"),
        PathBuf::from(r"C:\tools\bin"),
    ]
    .into_iter()
    .collect::<Vec<_>>();
    let path = std::env::join_paths(existing)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let desired = root.join(r"microsoft-17\bin");

    let updated = build_java_path(&path, &root, &desired).unwrap();
    let entries = std::env::split_paths(&updated).collect::<Vec<_>>();
    assert_eq!(entries[0], desired);
    assert!(entries.contains(&PathBuf::from(r"C:\Java\external\bin")));
    assert!(entries.contains(&PathBuf::from(r"C:\tools\bin")));
    assert!(!entries.contains(&root.join(r"temurin-21\bin")));
    assert!(!entries.contains(&root.join(r"current\bin")));
}

#[test]
fn repeated_path_replacement_does_not_duplicate_desired_entry() {
    let root = PathBuf::from(r"C:\Users\user\.wsdk\candidates\java");
    let desired = root.join(r"temurin-21\bin");
    let first = build_java_path(r"C:\Windows\System32", &root, &desired).unwrap();
    let second = build_java_path(&first, &root, &desired).unwrap();
    assert_eq!(
        std::env::split_paths(&second)
            .filter(|entry| entry == &desired)
            .count(),
        1
    );
}

#[test]
fn environment_delta_has_only_the_two_supported_assignments() {
    let delta = EnvironmentDelta::java(
        PathBuf::from(r"C:\jdk"),
        "C:\\jdk\\bin;C:\\Windows".to_owned(),
    );
    let value = serde_json::to_value(delta).unwrap();
    assert_eq!(value["set"].as_object().unwrap().len(), 2);
    assert_eq!(value["set"]["JAVA_HOME"], r"C:\jdk");
}

#[test]
#[cfg(windows)]
fn junction_controller_switches_and_reports_default() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let first = Selector::from_str("temurin-21").unwrap();
    let second = Selector::from_str("microsoft-17").unwrap();
    std::fs::create_dir_all(paths.candidate(&first)).unwrap();
    std::fs::create_dir_all(paths.candidate(&second)).unwrap();
    let controller = JunctionController::new(paths.clone());

    controller
        .set_default(&first, &paths.candidate(&first))
        .unwrap();
    assert_eq!(controller.current_default().unwrap(), Some(first));
    controller
        .set_default(&second, &paths.candidate(&second))
        .unwrap();
    assert_eq!(controller.current_default().unwrap(), Some(second));
}

#[test]
#[cfg(windows)]
fn junction_controller_rejects_target_outside_candidates() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let selector = Selector::from_str("temurin-21").unwrap();
    assert!(
        JunctionController::new(paths)
            .set_default(&selector, temp.path())
            .is_err()
    );
}
