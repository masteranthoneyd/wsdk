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
