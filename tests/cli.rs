use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn version_prints_the_package_version() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .arg("version")
        .assert()
        .success()
        .stdout(predicate::str::contains("wsdk 0.1.0"));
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
fn sdk_commands_reject_any_sdk_other_than_java() {
    for command in ["list", "install", "use", "default", "current", "uninstall"] {
        let mut args = vec![command, "maven"];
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
fn environment_json_flag_is_limited_to_use_and_default() {
    Command::cargo_bin("wsdk")
        .unwrap()
        .args(["current", "java", "--env-json"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("unexpected argument"));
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
