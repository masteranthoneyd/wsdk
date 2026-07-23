use std::path::PathBuf;

use super::{Distribution, JavaVersion, Selector};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PackageRecord {
    pub distribution: Distribution,
    pub distribution_name: String,
    pub java_major: u32,
    pub resolved_version: JavaVersion,
    pub os: String,
    pub architecture: String,
    pub archive_type: String,
    pub download_url: String,
    pub sha256: String,
    pub archive_size: Option<u64>,
    pub archive_root_prefix: Option<String>,
    pub java_home_relative_path: PathBuf,
    pub install_folder_name: String,
    pub preview: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallationRecord {
    pub sdk: String,
    pub selector: Selector,
    pub resolved_version: JavaVersion,
    pub java_home: PathBuf,
    pub source_url: String,
    pub sha256: String,
    pub installed_at: String,
}
