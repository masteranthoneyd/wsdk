use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256, Sha512};

use crate::error::WsdkError;

pub fn verify_sha256(path: &Path, expected: &str) -> Result<(), WsdkError> {
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(WsdkError::Checksum(
            "Expected SHA-256 is invalid".to_owned(),
        ));
    }
    let mut file = File::open(path)
        .map_err(|error| WsdkError::Download(format!("Cannot open downloaded archive: {error}")))?;
    let mut digest = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            WsdkError::Download(format!("Cannot read downloaded archive: {error}"))
        })?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    let actual = format!("{:x}", digest.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(WsdkError::Checksum(format!(
            "SHA-256 mismatch: expected {expected}, received {actual}"
        )));
    }
    Ok(())
}

pub fn verify_sha512(path: &Path, expected: &str) -> Result<(), WsdkError> {
    if expected.len() != 128 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(WsdkError::Checksum(
            "Expected SHA-512 is invalid".to_owned(),
        ));
    }
    let mut file = File::open(path)
        .map_err(|error| WsdkError::Download(format!("Cannot open downloaded archive: {error}")))?;
    let mut digest = Sha512::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            WsdkError::Download(format!("Cannot read downloaded archive: {error}"))
        })?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    let actual = format!("{:x}", digest.finalize());
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(WsdkError::Checksum(format!(
            "SHA-512 mismatch: expected {expected}, received {actual}"
        )));
    }
    Ok(())
}

pub fn extract_maven_zip(archive_path: &Path, staging: &Path) -> Result<PathBuf, WsdkError> {
    extract_jdk_zip(archive_path, staging, None, "").or_else(|_| {
        // Maven ZIPs have a single top-level apache-maven-* directory. Reuse the
        // hardened extractor, then validate Maven's executable layout below.
        let file = File::open(archive_path)
            .map_err(|error| WsdkError::Archive(format!("Cannot open ZIP archive: {error}")))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|error| WsdkError::Archive(format!("Invalid ZIP archive: {error}")))?;
        let root = (0..archive.len())
            .find_map(|i| {
                archive
                    .by_index(i)
                    .ok()
                    .and_then(|e| e.name().split('/').next().map(str::to_owned))
            })
            .filter(|n| n.starts_with("apache-maven-"))
            .ok_or_else(|| {
                WsdkError::Archive("Maven ZIP has no apache-maven root directory".to_owned())
            })?;
        // The first call only fails validation after extraction, so staging is populated safely.
        let home = staging.join(root);
        if home.join("bin").join("mvn.cmd").is_file()
            && home.join("bin").join("mvnDebug.cmd").is_file()
        {
            Ok(home)
        } else {
            Err(WsdkError::Archive(
                "Extracted Maven is missing bin\\mvn.cmd or bin\\mvnDebug.cmd".to_owned(),
            ))
        }
    })
}

pub fn extract_jdk_zip(
    archive_path: &Path,
    staging: &Path,
    archive_root_prefix: Option<&str>,
    java_home_relative_path: &str,
) -> Result<PathBuf, WsdkError> {
    let file = File::open(archive_path)
        .map_err(|error| WsdkError::Archive(format!("Cannot open ZIP archive: {error}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| WsdkError::Archive(format!("Invalid ZIP archive: {error}")))?;

    let mut validated_names = Vec::with_capacity(archive.len());
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| WsdkError::Archive(format!("Invalid ZIP entry: {error}")))?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(WsdkError::Archive(
                "ZIP archive contains a symbolic link".to_owned(),
            ));
        }
        validated_names.push(safe_relative_path(entry.name())?);
    }

    fs::create_dir_all(staging)
        .map_err(|error| WsdkError::Access(format!("Cannot create staging directory: {error}")))?;
    for (index, relative) in validated_names.into_iter().enumerate() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| WsdkError::Archive(format!("Invalid ZIP entry: {error}")))?;
        let output = staging.join(&relative);
        if !output.starts_with(staging) {
            return Err(WsdkError::Archive(
                "ZIP entry escapes the staging directory".to_owned(),
            ));
        }
        if entry.is_dir() {
            fs::create_dir_all(&output).map_err(access_error)?;
            continue;
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).map_err(access_error)?;
        }
        let mut destination = File::create(&output).map_err(access_error)?;
        std::io::copy(&mut entry, &mut destination).map_err(|error| {
            WsdkError::Archive(format!("Cannot extract {}: {error}", relative.display()))
        })?;
        destination.flush().map_err(access_error)?;
    }

    let root = match archive_root_prefix {
        Some(prefix) if !prefix.is_empty() => staging.join(safe_relative_path(prefix)?),
        _ => staging.to_path_buf(),
    };
    let home = if java_home_relative_path.is_empty() {
        root
    } else {
        root.join(safe_relative_path(java_home_relative_path)?)
    };
    if !home.starts_with(staging) {
        return Err(WsdkError::Archive(
            "Java home escapes the staging directory".to_owned(),
        ));
    }
    for executable in ["java.exe", "javac.exe"] {
        let expected = home.join("bin").join(executable);
        if !expected.is_file() {
            return Err(WsdkError::Archive(format!(
                "Extracted JDK is missing {}",
                expected.display()
            )));
        }
    }
    Ok(home)
}

fn safe_relative_path(name: &str) -> Result<PathBuf, WsdkError> {
    let normalized = name.replace('\\', "/");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.starts_with("//")
        || normalized.contains(':')
    {
        return Err(WsdkError::Archive(format!("Unsafe ZIP entry: {name}")));
    }
    let path = Path::new(&normalized);
    if path.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return Err(WsdkError::Archive(format!("Unsafe ZIP entry: {name}")));
    }
    Ok(path.to_path_buf())
}

fn access_error(error: std::io::Error) -> WsdkError {
    WsdkError::Access(error.to_string())
}
