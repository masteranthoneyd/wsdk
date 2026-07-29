use std::fs;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::application::{Downloader, InstallProgress};
use crate::error::WsdkError;
use crate::infrastructure::{
    FeedFetcher, HttpFeedFetcher, JunctionController, MutationLock, WsdkPaths, extract_maven_zip,
    verify_sha512,
};

pub const SOURCE_ID: &str = "apache-maven-central";
pub const METADATA_URL: &str =
    "https://repo.maven.apache.org/maven2/org/apache/maven/apache-maven/maven-metadata.xml";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MavenPackage {
    pub selector: String,
    pub version: String,
    pub zip_url: String,
    pub checksum_url: String,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MavenRecord {
    pub selector: String,
    pub version: String,
    pub home: PathBuf,
    pub source_url: String,
    pub sha512: String,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MavenRow {
    pub selector: String,
    pub version: String,
    pub installed: bool,
    pub default: bool,
}

pub fn parse_selector(value: &str) -> Result<String, WsdkError> {
    let mut parts = value.split('.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(major), Some(minor), None)
            if major.parse::<u32>().is_ok_and(|v| v > 0) && minor.parse::<u32>().is_ok() =>
        {
            Ok(value.to_owned())
        }
        _ => Err(WsdkError::InvalidInput(format!(
            "Invalid Maven selector '{value}'. Expected <major>.<minor>"
        ))),
    }
}

pub fn parse_metadata(bytes: &[u8]) -> Result<Vec<MavenPackage>, WsdkError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| WsdkError::Metadata("Maven Central metadata is not UTF-8".to_owned()))?;
    let mut versions = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + 9..];
        let Some(end) = after.find("</version>") else {
            break;
        };
        let version = after[..end].trim();
        rest = &after[end + 10..];
        let p: Vec<_> = version.split('.').collect();
        if p.len() == 3 && p.iter().all(|n| n.parse::<u32>().is_ok()) {
            versions.push((
                p[0].parse::<u32>().unwrap(),
                p[1].parse::<u32>().unwrap(),
                p[2].parse::<u32>().unwrap(),
                version.to_owned(),
            ));
        }
    }
    versions.sort_by(|a, b| b.cmp(a));
    versions.dedup();
    let mut result = Vec::new();
    for (major, minor, _, version) in versions {
        let selector = format!("{major}.{minor}");
        if result.iter().any(|p: &MavenPackage| p.selector == selector) {
            continue;
        }
        let base = format!(
            "https://repo.maven.apache.org/maven2/org/apache/maven/apache-maven/{version}/apache-maven-{version}-bin.zip"
        );
        result.push(MavenPackage {
            selector,
            version,
            checksum_url: format!("{base}.sha512"),
            zip_url: base,
        });
    }
    result.sort_by(|a, b| a.selector.cmp(&b.selector));
    Ok(result)
}

pub fn load_metadata(paths: &WsdkPaths) -> Result<(Vec<MavenPackage>, bool), WsdkError> {
    let cache = paths.metadata().join("maven-central.xml");
    match HttpFeedFetcher::new(METADATA_URL)?
        .fetch()
        .and_then(|bytes| parse_metadata(&bytes).map(|packages| (bytes, packages)))
    {
        Ok((bytes, packages)) => {
            let temporary = cache.with_extension(format!("xml.{}.tmp", std::process::id()));
            fs::write(&temporary, bytes).map_err(|e| {
                WsdkError::Access(format!("Cannot write Maven metadata cache: {e}"))
            })?;
            fs::rename(&temporary, &cache).map_err(|e| {
                WsdkError::Access(format!("Cannot replace Maven metadata cache: {e}"))
            })?;
            Ok((packages, false))
        }
        Err(online) => fs::read(&cache)
            .map_err(|_| online)
            .and_then(|bytes| parse_metadata(&bytes).map(|packages| (packages, true))),
    }
}

pub fn list(
    paths: &WsdkPaths,
    packages: &[MavenPackage],
    defaults: &JunctionController,
) -> Result<Vec<MavenRow>, WsdkError> {
    let records = load(paths)?;
    let default = defaults.current_maven_default()?;
    let mut rows = Vec::new();
    for package in packages {
        let record = records.iter().find(|r| r.selector == package.selector);
        rows.push(MavenRow {
            selector: package.selector.clone(),
            version: record
                .map(|r| r.version.clone())
                .unwrap_or_else(|| package.version.clone()),
            installed: record.is_some(),
            default: default.as_deref() == Some(&package.selector),
        });
    }
    for record in &records {
        if !rows.iter().any(|r| r.selector == record.selector) {
            rows.push(MavenRow {
                selector: record.selector.clone(),
                version: record.version.clone(),
                installed: true,
                default: default.as_deref() == Some(&record.selector),
            });
        }
    }
    rows.sort_by(|a, b| a.selector.cmp(&b.selector));
    Ok(rows)
}

pub fn install<D: Downloader>(
    paths: &WsdkPaths,
    package: &MavenPackage,
    checksum: &str,
    downloader: &D,
    progress: &dyn InstallProgress,
    defaults: &JunctionController,
) -> Result<(MavenRecord, bool, bool), WsdkError> {
    paths.ensure_layout()?;
    let _lock = MutationLock::acquire(paths)?;
    let mut records = load(paths)?;
    if let Some(record) = records.iter().find(|r| r.selector == package.selector) {
        validate(record)?;
        return Ok((record.clone(), true, false));
    }
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        time::OffsetDateTime::now_utc().unix_timestamp_nanos()
    );
    let partial = paths.tmp().join(format!("maven-{suffix}.partial"));
    let staging = paths.tmp().join(format!("maven-{suffix}.staging"));
    let final_home = paths.maven_candidate(&package.selector);
    let result = (|| {
        downloader.download(&package.zip_url, &partial, progress)?;
        progress.verifying();
        verify_sha512(&partial, checksum)?;
        progress.extracting();
        let staged = extract_maven_zip(&partial, &staging)?;
        fs::rename(staged, &final_home)
            .map_err(|e| WsdkError::Access(format!("Cannot commit Maven installation: {e}")))?;
        let record = MavenRecord {
            selector: package.selector.clone(),
            version: package.version.clone(),
            home: final_home.clone(),
            source_url: package.zip_url.clone(),
            sha512: checksum.to_owned(),
        };
        records.push(record.clone());
        save(paths, &records)?;
        let became_default = defaults.current_maven_default()?.is_none();
        if became_default {
            defaults.set_maven_default(&record.selector, &record.home)?;
        }
        progress.completed();
        Ok((record, false, became_default))
    })();
    let _ = fs::remove_file(&partial);
    let _ = fs::remove_dir_all(&staging);
    result
}

pub fn load(paths: &WsdkPaths) -> Result<Vec<MavenRecord>, WsdkError> {
    let p = paths.maven_installations_file();
    if !p.exists() {
        return Ok(Vec::new());
    }
    let data = fs::read(&p).map_err(|e| WsdkError::Access(e.to_string()))?;
    let state: State = serde_json::from_slice(&data)
        .map_err(|e| WsdkError::Corruption(format!("Cannot parse Maven state: {e}")))?;
    if state.schema_version != 1 {
        return Err(WsdkError::Corruption(
            "Unsupported Maven state schema".to_owned(),
        ));
    }
    Ok(state.installations)
}

pub fn record(paths: &WsdkPaths, selector: &str) -> Result<MavenRecord, WsdkError> {
    let record = load(paths)?
        .into_iter()
        .find(|r| r.selector == selector)
        .ok_or_else(|| {
            WsdkError::NotInstalled(format!(
                "Maven {selector} is not installed.\nRun: wsdk install maven {selector}"
            ))
        })?;
    validate(&record)?;
    Ok(record)
}

pub fn uninstall(
    paths: &WsdkPaths,
    selector: &str,
    defaults: &JunctionController,
) -> Result<(), WsdkError> {
    let _lock = MutationLock::acquire(paths)?;
    if defaults.current_maven_default()?.as_deref() == Some(selector) {
        return Err(WsdkError::DefaultProtected(format!(
            "Maven {selector} is the current default and cannot be uninstalled"
        )));
    }
    let mut records = load(paths)?;
    let index = records
        .iter()
        .position(|r| r.selector == selector)
        .ok_or_else(|| WsdkError::NotInstalled(format!("Maven {selector} is not installed.")))?;
    let record = records.remove(index);
    validate(&record)?;
    fs::remove_dir_all(&record.home)
        .map_err(|e| WsdkError::Access(format!("Cannot remove {}: {e}", record.home.display())))?;
    save(paths, &records)
}
fn save(paths: &WsdkPaths, records: &[MavenRecord]) -> Result<(), WsdkError> {
    let p = paths.maven_installations_file();
    let tmp = p.with_extension("tmp");
    let data = serde_json::to_vec_pretty(&State {
        schema_version: 1,
        installations: records.to_vec(),
    })
    .map_err(|e| WsdkError::Internal(e.to_string()))?;
    let mut f = fs::File::create(&tmp).map_err(|e| WsdkError::Access(e.to_string()))?;
    f.write_all(&data)
        .and_then(|_| f.sync_all())
        .map_err(|e| WsdkError::Access(e.to_string()))?;
    fs::rename(tmp, p).map_err(|e| WsdkError::Access(e.to_string()))
}
pub fn validate(record: &MavenRecord) -> Result<(), WsdkError> {
    if record.home.join("bin").join("mvn.cmd").is_file() {
        Ok(())
    } else {
        Err(WsdkError::Corruption(format!(
            "Maven installation {} is missing bin\\mvn.cmd",
            record.selector
        )))
    }
}
#[derive(Serialize, Deserialize)]
struct State {
    schema_version: u32,
    installations: Vec<MavenRecord>,
}

#[cfg(test)]
mod tests {
    use super::{parse_metadata, parse_selector};

    #[test]
    fn selector_requires_a_major_minor_release_line() {
        assert_eq!(parse_selector("3.9").unwrap(), "3.9");
        assert!(parse_selector("3").is_err());
        assert!(parse_selector("3.9.1").is_err());
    }

    #[test]
    fn metadata_uses_the_highest_ga_patch_per_release_line() {
        let packages = parse_metadata(b"<metadata><versioning><versions><version>3.9.6</version><version>3.9.11</version><version>4.0.0-rc-1</version><version>4.0.0</version></versions></versioning></metadata>").unwrap();
        assert_eq!(
            packages
                .iter()
                .map(|p| (&p.selector, &p.version))
                .collect::<Vec<_>>(),
            vec![
                (&"3.9".to_owned(), &"3.9.11".to_owned()),
                (&"4.0".to_owned(), &"4.0.0".to_owned())
            ]
        );
    }
}
