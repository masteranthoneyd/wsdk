use std::fs;
use std::path::PathBuf;
use std::str::FromStr;

use tempfile::TempDir;
use wsdk::domain::{Distribution, InstallationRecord, JavaVersion, Selector};
use wsdk::infrastructure::{MutationLock, StateStore, WsdkPaths};

fn installation(root: &std::path::Path) -> InstallationRecord {
    InstallationRecord {
        sdk: "java".to_owned(),
        selector: Selector::from_str("temurin-21").unwrap(),
        resolved_version: JavaVersion::from_str("21.0.8+9").unwrap(),
        java_home: root.join("candidates/java/temurin-21"),
        source_url: "https://example.invalid/jdk.zip".to_owned(),
        sha256: "a".repeat(64),
        installed_at: "2026-07-23T10:00:00Z".to_owned(),
    }
}

#[test]
fn paths_create_the_documented_layout_and_confine_candidates() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();

    for directory in [
        paths.bin(),
        paths.shell(),
        paths.java_candidates(),
        paths.archives(),
        paths.metadata(),
        paths.state(),
        paths.logs(),
        paths.java_hooks(),
        paths.tmp(),
    ] {
        assert!(directory.is_dir(), "missing {}", directory.display());
    }
    let selector = Selector::from_str("graalvm-community-21").unwrap();
    assert_eq!(
        paths.candidate(&selector),
        paths.java_candidates().join("graalvm-community-21")
    );
}

#[test]
fn state_round_trips_with_schema_and_atomic_replacement() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let store = StateStore::new(paths.clone());

    store.replace(&[installation(paths.root())]).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded, vec![installation(paths.root())]);
    assert!(!paths.state().join("installations.json.tmp").exists());
}

#[test]
fn state_rejects_unknown_schema_and_malformed_json() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let file = paths.installations_file();

    fs::write(&file, r#"{"schema_version":2,"installations":[]}"#).unwrap();
    assert!(StateStore::new(paths.clone()).load().is_err());
    fs::write(&file, b"not-json").unwrap();
    assert!(StateStore::new(paths).load().is_err());
}

#[test]
fn health_check_requires_java_and_javac_inside_the_recorded_home() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let record = installation(paths.root());
    fs::create_dir_all(record.java_home.join("bin")).unwrap();
    fs::write(record.java_home.join("bin/java.exe"), []).unwrap();
    assert!(
        StateStore::new(paths.clone())
            .validate_healthy(&record)
            .is_err()
    );
    fs::write(record.java_home.join("bin/javac.exe"), []).unwrap();
    StateStore::new(paths).validate_healthy(&record).unwrap();
}

#[test]
fn second_mutation_lock_reports_busy() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let first = MutationLock::acquire(&paths).unwrap();
    assert!(MutationLock::acquire(&paths).is_err());
    drop(first);
    MutationLock::acquire(&paths).unwrap();
}

#[test]
fn cleanup_removes_only_owned_tmp_artifacts() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    fs::create_dir_all(paths.tmp().join("install-123.staging")).unwrap();
    fs::write(paths.tmp().join("download-123.partial"), b"partial").unwrap();
    fs::write(paths.tmp().join("keep.txt"), b"keep").unwrap();
    let outside = temp.path().join("outside.txt");
    fs::write(&outside, b"outside").unwrap();

    paths.cleanup_stale_artifacts().unwrap();

    assert!(!paths.tmp().join("install-123.staging").exists());
    assert!(!paths.tmp().join("download-123.partial").exists());
    assert!(paths.tmp().join("keep.txt").exists());
    assert!(outside.exists());
}

#[test]
fn state_rejects_java_home_outside_the_candidate_slot() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let mut record = installation(paths.root());
    record.java_home = PathBuf::from(r"C:\Windows");
    assert!(StateStore::new(paths).replace(&[record]).is_err());
}

#[test]
fn state_rejects_parent_directory_traversal_inside_java_home() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let mut record = installation(paths.root());
    record.java_home = paths.candidate(&record.selector).join("..").join("escape");
    assert!(StateStore::new(paths).replace(&[record]).is_err());
}

#[test]
fn state_rejects_insecure_urls_invalid_hashes_and_mismatched_majors() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let store = StateStore::new(paths.clone());

    let mut record = installation(paths.root());
    record.source_url = "http://example.invalid/jdk.zip".to_owned();
    assert!(store.replace(std::slice::from_ref(&record)).is_err());

    record = installation(paths.root());
    record.sha256 = "invalid".to_owned();
    assert!(store.replace(std::slice::from_ref(&record)).is_err());

    record = installation(paths.root());
    record.resolved_version = JavaVersion::from_str("17.0.12+7").unwrap();
    assert!(store.replace(std::slice::from_ref(&record)).is_err());
}

#[test]
fn state_load_rejects_semantically_tampered_records() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let store = StateStore::new(paths.clone());
    store.replace(&[installation(paths.root())]).unwrap();
    let file = paths.installations_file();
    let tampered = fs::read_to_string(&file)
        .unwrap()
        .replace("https://", "http://");
    fs::write(file, tampered).unwrap();
    assert!(store.load().is_err());
}

#[test]
fn distribution_type_remains_feed_independent() {
    assert_eq!(Distribution::Temurin.id(), "temurin");
}
