use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::domain::{InstallationRecord, JavaVersion, Selector};
use crate::error::WsdkError;

use super::WsdkPaths;

#[derive(Clone, Debug)]
pub struct StateStore {
    paths: WsdkPaths,
}

impl StateStore {
    pub fn new(paths: WsdkPaths) -> Self {
        Self { paths }
    }

    pub fn load(&self) -> Result<Vec<InstallationRecord>, WsdkError> {
        let path = self.paths.installations_file();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let bytes = fs::read(&path).map_err(access_error)?;
        let state: PersistedState = serde_json::from_slice(&bytes).map_err(|error| {
            WsdkError::Corruption(format!("Cannot parse {}: {error}", path.display()))
        })?;
        if state.schema_version != 1 {
            return Err(WsdkError::Corruption(format!(
                "Unsupported installations schema version {}",
                state.schema_version
            )));
        }
        let records = state
            .installations
            .into_iter()
            .map(TryInto::try_into)
            .collect::<Result<Vec<_>, _>>()?;
        for record in &records {
            self.validate_record_path(record)?;
        }
        Ok(records)
    }

    pub fn replace(&self, records: &[InstallationRecord]) -> Result<(), WsdkError> {
        self.paths.ensure_layout()?;
        for record in records {
            self.validate_record_path(record)?;
        }
        let persisted = PersistedState {
            schema_version: 1,
            installations: records.iter().map(PersistedInstallation::from).collect(),
        };
        let bytes = serde_json::to_vec_pretty(&persisted)
            .map_err(|error| WsdkError::Internal(error.to_string()))?;
        atomic_replace(&self.paths.installations_file(), &bytes)
    }

    pub fn validate_healthy(&self, record: &InstallationRecord) -> Result<(), WsdkError> {
        self.validate_record_path(record)?;
        for executable in ["java.exe", "javac.exe"] {
            let path = record.java_home.join("bin").join(executable);
            if !path.is_file() {
                return Err(WsdkError::Corruption(format!(
                    "Java installation {} is missing {}",
                    record.selector,
                    path.display()
                )));
            }
        }
        Ok(())
    }

    fn validate_record_path(&self, record: &InstallationRecord) -> Result<(), WsdkError> {
        let expected_slot = absolute(&self.paths.candidate(&record.selector))?;
        let java_home = absolute(&record.java_home)?;
        if !java_home.starts_with(&expected_slot) {
            return Err(WsdkError::Corruption(format!(
                "Java home for {} is outside its managed candidate slot",
                record.selector
            )));
        }
        let source_url = url::Url::parse(&record.source_url).map_err(|_| {
            WsdkError::Corruption(format!(
                "State source URL for {} is invalid",
                record.selector
            ))
        })?;
        if source_url.scheme() != "https" {
            return Err(WsdkError::Corruption(format!(
                "State source URL for {} must use HTTPS",
                record.selector
            )));
        }
        if record.sha256.len() != 64 || !record.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(WsdkError::Corruption(format!(
                "State SHA-256 for {} is invalid",
                record.selector
            )));
        }
        if record.resolved_version.major() != record.selector.major() {
            return Err(WsdkError::Corruption(format!(
                "State Java version for {} has a mismatched major",
                record.selector
            )));
        }
        time::OffsetDateTime::parse(
            &record.installed_at,
            &time::format_description::well_known::Rfc3339,
        )
        .map_err(|_| {
            WsdkError::Corruption(format!(
                "State installation timestamp for {} is invalid",
                record.selector
            ))
        })?;
        Ok(())
    }
}

fn absolute(path: &Path) -> Result<PathBuf, WsdkError> {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err(WsdkError::Corruption(
            "State path contains relative traversal components".to_owned(),
        ));
    }
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|current| current.join(path))
            .map_err(access_error)
    }
}

fn atomic_replace(path: &Path, contents: &[u8]) -> Result<(), WsdkError> {
    let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let backup = path.with_extension(format!("json.{}.bak", std::process::id()));
    let mut file = File::create(&temporary).map_err(access_error)?;
    file.write_all(contents).map_err(access_error)?;
    file.sync_all().map_err(access_error)?;
    drop(file);

    let had_original = path.exists();
    if had_original {
        fs::rename(path, &backup).map_err(access_error)?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        if had_original {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temporary);
        return Err(access_error(error));
    }
    if had_original {
        fs::remove_file(backup).map_err(access_error)?;
    }
    Ok(())
}

fn access_error(error: std::io::Error) -> WsdkError {
    WsdkError::Access(error.to_string())
}

#[derive(Debug, Deserialize, Serialize)]
struct PersistedState {
    schema_version: u32,
    installations: Vec<PersistedInstallation>,
}

#[derive(Debug, Deserialize, Serialize)]
struct PersistedInstallation {
    sdk: String,
    selector: String,
    distribution: String,
    major: u32,
    resolved_version: String,
    java_home: PathBuf,
    source_url: String,
    sha256: String,
    installed_at: String,
}

impl From<&InstallationRecord> for PersistedInstallation {
    fn from(record: &InstallationRecord) -> Self {
        Self {
            sdk: record.sdk.clone(),
            selector: record.selector.to_string(),
            distribution: record.selector.distribution().id().to_owned(),
            major: record.selector.major(),
            resolved_version: record.resolved_version.to_string(),
            java_home: record.java_home.clone(),
            source_url: record.source_url.clone(),
            sha256: record.sha256.clone(),
            installed_at: record.installed_at.clone(),
        }
    }
}

impl TryFrom<PersistedInstallation> for InstallationRecord {
    type Error = WsdkError;

    fn try_from(record: PersistedInstallation) -> Result<Self, Self::Error> {
        let selector = Selector::from_str(&record.selector)
            .map_err(|_| WsdkError::Corruption("State contains an invalid selector".to_owned()))?;
        if record.sdk != "java"
            || record.distribution != selector.distribution().id()
            || record.major != selector.major()
        {
            return Err(WsdkError::Corruption(
                "State installation fields are inconsistent".to_owned(),
            ));
        }
        let resolved_version = JavaVersion::from_str(&record.resolved_version).map_err(|_| {
            WsdkError::Corruption("State contains an invalid Java version".to_owned())
        })?;
        Ok(InstallationRecord {
            sdk: record.sdk,
            selector,
            resolved_version,
            java_home: record.java_home,
            source_url: record.source_url,
            sha256: record.sha256,
            installed_at: record.installed_at,
        })
    }
}
