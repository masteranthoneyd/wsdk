use std::fs::{self, File};
use std::io::Write;

use sha2::{Digest, Sha256};
use tempfile::TempDir;
use wsdk::infrastructure::{extract_jdk_zip, verify_sha256};
use zip::write::SimpleFileOptions;

fn zip_with_entries(path: &std::path::Path, entries: &[(&str, &[u8])]) {
    let file = File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    for (name, contents) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(contents).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn checksum_verification_accepts_match_and_rejects_mismatch() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("jdk.zip");
    fs::write(&archive, b"jdk archive").unwrap();
    let expected = format!("{:x}", Sha256::digest(b"jdk archive"));
    verify_sha256(&archive, &expected).unwrap();
    assert!(verify_sha256(&archive, &"0".repeat(64)).is_err());
}

#[test]
fn extracts_expected_root_and_validates_java_home() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("jdk.zip");
    let staging = temp.path().join("staging");
    zip_with_entries(
        &archive,
        &[
            ("jdk-21/bin/java.exe", b"java"),
            ("jdk-21/bin/javac.exe", b"javac"),
            ("jdk-21/release", b"JAVA_VERSION=21"),
        ],
    );
    let home = extract_jdk_zip(&archive, &staging, Some("jdk-21"), "").unwrap();
    assert_eq!(home, staging.join("jdk-21"));
    assert!(home.join("bin/java.exe").is_file());
}

#[test]
fn rejects_missing_java_tools() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("jdk.zip");
    zip_with_entries(&archive, &[("jdk/bin/java.exe", b"java")]);
    assert!(extract_jdk_zip(&archive, &temp.path().join("staging"), Some("jdk"), "").is_err());
}

#[test]
fn rejects_zip_slip_absolute_drive_and_mixed_separator_entries() {
    for unsafe_name in [
        "../escape.txt",
        "jdk/../../escape.txt",
        "/absolute.txt",
        "\\\\server\\share\\escape.txt",
        "C:/Windows/escape.txt",
        "C:\\Windows\\escape.txt",
        "jdk/..\\escape.txt",
    ] {
        let temp = TempDir::new().unwrap();
        let archive = temp.path().join("unsafe.zip");
        zip_with_entries(&archive, &[(unsafe_name, b"escape")]);
        assert!(
            extract_jdk_zip(&archive, &temp.path().join("staging"), None, "").is_err(),
            "accepted {unsafe_name}"
        );
        assert!(!temp.path().join("escape.txt").exists());
    }
}

#[test]
fn rejects_symlink_entries() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("link.zip");
    let file = File::create(&archive).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    zip.start_file(
        "jdk/link",
        SimpleFileOptions::default().unix_permissions(0o120777),
    )
    .unwrap();
    zip.write_all(b"../../outside").unwrap();
    zip.finish().unwrap();
    assert!(extract_jdk_zip(&archive, &temp.path().join("staging"), None, "").is_err());
}

#[test]
fn corrupt_zip_is_rejected() {
    let temp = TempDir::new().unwrap();
    let archive = temp.path().join("corrupt.zip");
    fs::write(&archive, b"not a zip").unwrap();
    assert!(extract_jdk_zip(&archive, &temp.path().join("staging"), None, "").is_err());
}
