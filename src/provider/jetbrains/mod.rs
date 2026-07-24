mod dto;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use url::Url;

use crate::domain::{Distribution, JavaVersion, PackageRecord, Selector};
use crate::error::WsdkError;

use dto::{FeedDto, JdkDto, PackageDto};

pub const FEED_URL: &str = "https://download.jetbrains.com/jdk/feed/v1/jdks.json";

pub fn parse_packages(bytes: &[u8]) -> Result<Vec<PackageRecord>, WsdkError> {
    let feed: FeedDto = serde_json::from_slice(bytes).map_err(|error| {
        WsdkError::Metadata(format!("JetBrains JDK Feed is malformed: {error}"))
    })?;
    let mut latest = BTreeMap::<(Distribution, u32), PackageRecord>::new();

    for jdk in feed.jdks {
        let Some(distribution) = mapped_distribution(&jdk) else {
            continue;
        };
        if jdk.preview {
            continue;
        }
        let _feed_version = JavaVersion::from_str(&jdk.jdk_version).map_err(|_| {
            WsdkError::Metadata(format!(
                "Feed contains an invalid Java version: {}",
                jdk.jdk_version
            ))
        })?;

        for package in jdk
            .packages
            .iter()
            .filter(|package| eligible_package(package))
        {
            let record = map_package(distribution, &jdk, package)?;
            let key = (distribution, jdk.jdk_version_major);
            if latest
                .get(&key)
                .is_none_or(|current| record.resolved_version > current.resolved_version)
            {
                latest.insert(key, record);
            }
        }
    }

    Ok(latest.into_values().collect())
}

fn mapped_distribution(jdk: &JdkDto) -> Option<Distribution> {
    let (distribution, prefix) = match (jdk.vendor.as_str(), jdk.product.as_str()) {
        ("Eclipse", "Temurin") => (Distribution::Temurin, "temurin-"),
        ("Microsoft", "OpenJDK") => (Distribution::Microsoft, "ms-"),
        ("Amazon", "Corretto") => (Distribution::Corretto, "corretto-"),
        ("Azul", product) if product.starts_with("Zulu Community") => (Distribution::Zulu, "azul-"),
        ("BellSoft", "Liberica JDK") => (Distribution::Liberica, "liberica-"),
        ("Oracle", "OpenJDK") => (Distribution::OpenJdk, "openjdk-"),
        ("GraalVM", "Community Edition") => (Distribution::GraalVmCommunity, "graalvm-ce-"),
        _ => return None,
    };
    let suffix = jdk.suggested_sdk_name.strip_prefix(prefix)?;
    let modern_major = suffix
        .parse::<u32>()
        .is_ok_and(|major| major == jdk.jdk_version_major);
    let legacy_java_8 = jdk.jdk_version_major == 8 && suffix == "1.8";
    (modern_major || legacy_java_8).then_some(distribution)
}

fn eligible_package(package: &PackageDto) -> bool {
    package.os.eq_ignore_ascii_case("windows")
        && package.arch == "x86_64"
        && package.package_type.eq_ignore_ascii_case("zip")
}

fn map_package(
    distribution: Distribution,
    jdk: &JdkDto,
    package: &PackageDto,
) -> Result<PackageRecord, WsdkError> {
    let resolved_version = JavaVersion::from_str(&package.version).map_err(|_| {
        WsdkError::Metadata(format!(
            "Feed contains an invalid package version: {}",
            package.version
        ))
    })?;
    if resolved_version.major() != jdk.jdk_version_major {
        return Err(WsdkError::Metadata(format!(
            "Feed package major does not match {}",
            jdk.jdk_version_major
        )));
    }
    let download_url = package.url.as_deref().ok_or_else(|| {
        WsdkError::Metadata("Feed package is missing its download URL".to_owned())
    })?;
    let parsed_url = Url::parse(download_url)
        .map_err(|_| WsdkError::Metadata("Feed package has an invalid download URL".to_owned()))?;
    if parsed_url.scheme() != "https" {
        return Err(WsdkError::Metadata(
            "Feed package download URL must use HTTPS".to_owned(),
        ));
    }
    let sha256 = package
        .sha256
        .as_deref()
        .ok_or_else(|| WsdkError::Metadata("Feed package is missing its SHA-256".to_owned()))?;
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(WsdkError::Metadata(
            "Feed package has an invalid SHA-256".to_owned(),
        ));
    }
    let selector = Selector::new(distribution, jdk.jdk_version_major)
        .expect("Feed Java majors are positive after version validation");

    Ok(PackageRecord {
        distribution,
        distribution_name: distribution.display_name().to_owned(),
        java_major: jdk.jdk_version_major,
        resolved_version,
        os: "windows".to_owned(),
        architecture: "x86_64".to_owned(),
        archive_type: "zip".to_owned(),
        download_url: download_url.to_owned(),
        sha256: sha256.to_ascii_lowercase(),
        archive_size: package.archive_size,
        archive_root_prefix: package.package_root_prefix.clone(),
        java_home_relative_path: PathBuf::from(&package.package_to_java_home_prefix),
        install_folder_name: selector.to_string(),
        preview: false,
    })
}
