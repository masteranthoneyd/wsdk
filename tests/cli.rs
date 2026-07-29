use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;
use wsdk::domain::{InstallationRecord, JavaVersion, Selector};
use wsdk::infrastructure::{JunctionController, StateStore, WsdkPaths};

#[test]
fn version_prints_the_package_version() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .arg("version")
        .assert()
        .success()
        .stdout(predicate::str::contains("wsdk 0.2.0"));
}

#[test]
fn help_lists_the_v1_commands() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .arg("help")
        .assert()
        .success()
        .stdout(predicate::str::contains("list"))
        .stdout(predicate::str::contains("install"))
        .stdout(predicate::str::contains("use"))
        .stdout(predicate::str::contains("default"))
        .stdout(predicate::str::contains("current"))
        .stdout(predicate::str::contains("uninstall"));
}

#[test]
fn unknown_command_is_an_invalid_input_error() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .arg("unknown")
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("unknown command"));
}

#[test]
fn every_v1_command_has_successful_help() {
    for command in ["list", "install", "use", "default", "current", "uninstall"] {
        Command::cargo_bin("wsdk")
            .unwrap()
            .args([command, "--help"])
            .assert()
            .success()
            .stdout(predicate::str::contains("Usage:"));
    }
}

#[test]
fn sdk_commands_reject_unknown_sdk() {
    for command in ["list", "install", "use", "default", "current", "uninstall"] {
        let mut args = vec![command, "gradle"];
        if matches!(command, "install" | "use" | "default" | "uninstall") {
            args.push("temurin-21");
        }
        Command::cargo_bin("wsdk")
            .unwrap()
            .args(args)
            .assert()
            .code(2)
            .stdout(predicate::str::is_empty())
            .stderr(predicate::str::contains("only supports java"));
    }
}

#[test]
fn current_env_json_is_limited_to_maven() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .args(["current", "java", "--env-json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "--env-json is only supported by current maven",
        ));
}

#[test]
fn syntactically_valid_unknown_distribution_has_unsupported_exit_code() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .args(["install", "java", "oracle-21"])
        .assert()
        .code(3)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("Unsupported Java distribution"));
}

#[test]
fn malformed_selector_remains_an_invalid_input_error() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .args(["install", "java", "temurin-zero"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("Invalid Java selector"));
}

#[test]
fn use_env_json_stdout_is_parseable_json_and_stderr_is_empty() {
    let profile = TempDir::new().unwrap();
    let paths = WsdkPaths::new(profile.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let selector = "temurin-21".parse::<Selector>().unwrap();
    let java_home = paths.candidate(&selector);
    std::fs::create_dir_all(java_home.join("bin")).unwrap();
    std::fs::write(java_home.join("bin/java.exe"), b"java").unwrap();
    std::fs::write(java_home.join("bin/javac.exe"), b"javac").unwrap();
    StateStore::new(paths)
        .replace(&[InstallationRecord {
            sdk: "java".to_owned(),
            selector,
            resolved_version: "21.0.8+9".parse::<JavaVersion>().unwrap(),
            java_home,
            source_url: "https://example.invalid/temurin.zip".to_owned(),
            sha256: "a".repeat(64),
            installed_at: "2026-07-24T00:00:00Z".to_owned(),
        }])
        .unwrap();

    let output = Command::cargo_bin("wsdk")
        .unwrap()
        .env("USERPROFILE", profile.path())
        .args(["use", "java", "temurin-21", "--env-json"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json["set"]["JAVA_HOME"].is_string());
    assert!(json["set"]["PATH"].is_string());
}

#[test]
fn current_maven_env_json_returns_the_stable_default_environment() {
    let profile = TempDir::new().unwrap();
    let paths = WsdkPaths::new(profile.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let home = paths.maven_candidate("3.9");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::write(home.join("bin/mvn.cmd"), b"mvn").unwrap();
    std::fs::write(home.join("bin/mvnDebug.cmd"), b"mvnDebug").unwrap();
    std::fs::write(
        paths.maven_installations_file(),
        serde_json::json!({
            "schema_version": 1,
            "installations": [{
                "selector": "3.9",
                "version": "3.9.16",
                "home": home,
                "source_url": "https://example.invalid/apache-maven.zip",
                "sha512": "a".repeat(128)
            }]
        })
        .to_string(),
    )
    .unwrap();
    JunctionController::new(paths.clone())
        .set_maven_default("3.9", &paths.maven_candidate("3.9"))
        .unwrap();

    let output = Command::cargo_bin("wsdk")
        .unwrap()
        .env("USERPROFILE", profile.path())
        .args(["current", "maven", "--env-json"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        json["set"]["MAVEN_HOME"],
        paths.maven_current().to_string_lossy().as_ref()
    );
    assert!(
        json["set"]["PATH"]
            .as_str()
            .unwrap()
            .contains("maven\\current\\bin")
    );
}
