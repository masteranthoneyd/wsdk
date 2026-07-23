use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub(super) struct FeedDto {
    pub jdks: Vec<JdkDto>,
}

#[derive(Debug, Deserialize)]
pub(super) struct JdkDto {
    pub vendor: String,
    pub product: String,
    #[serde(default)]
    pub preview: bool,
    pub jdk_version_major: u32,
    pub jdk_version: String,
    pub suggested_sdk_name: String,
    #[serde(default)]
    pub packages: Vec<PackageDto>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PackageDto {
    pub os: String,
    pub arch: String,
    pub version: String,
    pub url: Option<String>,
    pub package_type: String,
    pub package_root_prefix: Option<String>,
    #[serde(default)]
    pub package_to_java_home_prefix: String,
    pub archive_size: Option<u64>,
    pub sha256: Option<String>,
}
