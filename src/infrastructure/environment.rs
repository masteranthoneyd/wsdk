use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::domain::Selector;
use crate::error::WsdkError;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EnvironmentDelta {
    pub set: BTreeMap<String, String>,
}

impl EnvironmentDelta {
    pub fn java(java_home: PathBuf, path: String) -> Self {
        let mut set = BTreeMap::new();
        set.insert(
            "JAVA_HOME".to_owned(),
            java_home.to_string_lossy().into_owned(),
        );
        set.insert("PATH".to_owned(), path);
        Self { set }
    }

    pub fn maven(home: PathBuf, path: String) -> Self {
        let mut set = BTreeMap::new();
        set.insert("MAVEN_HOME".to_owned(), home.to_string_lossy().into_owned());
        set.insert("PATH".to_owned(), path);
        Self { set }
    }
}

pub fn build_maven_path(
    existing: &str,
    candidates: &Path,
    desired_bin: &Path,
) -> Result<String, WsdkError> {
    let mut entries = vec![desired_bin.to_path_buf()];
    entries.extend(std::env::split_paths(existing).filter(|entry| {
        let normalized = normalize(entry);
        let root = normalize(candidates);
        normalized
            .strip_prefix(&(root + "\\"))
            .is_none_or(|suffix| {
                let mut parts = suffix.split('\\');
                let selector = parts.next().unwrap_or_default();
                let leaf = parts.next().unwrap_or_default();
                !(parts.next().is_none()
                    && leaf.eq_ignore_ascii_case("bin")
                    && (selector.eq_ignore_ascii_case("current")
                        || selector.split('.').count() == 2))
            })
    }));
    std::env::join_paths(entries)
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| WsdkError::Corruption(format!("PATH contains an invalid entry: {e}")))
}

pub fn build_java_path(
    existing: &str,
    java_candidates: &Path,
    desired_bin: &Path,
) -> Result<String, WsdkError> {
    let mut entries = vec![desired_bin.to_path_buf()];
    entries.extend(
        std::env::split_paths(existing)
            .filter(|entry| !is_managed_java_bin(entry, java_candidates)),
    );
    std::env::join_paths(entries)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|error| WsdkError::Corruption(format!("PATH contains an invalid entry: {error}")))
}

fn is_managed_java_bin(entry: &Path, java_candidates: &Path) -> bool {
    let entry = normalize(entry);
    let root = normalize(java_candidates);
    let Some(suffix) = entry.strip_prefix(&(root + "\\")) else {
        return false;
    };
    let mut components = suffix.split('\\');
    let candidate = components.next().unwrap_or_default();
    let leaf = components.next().unwrap_or_default();
    if components.next().is_some() || !leaf.eq_ignore_ascii_case("bin") {
        return false;
    }
    candidate.eq_ignore_ascii_case("current") || Selector::from_str(candidate).is_ok()
}

fn normalize(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}
