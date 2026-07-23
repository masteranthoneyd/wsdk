use std::fs;
use std::path::Path;

use crate::domain::{Distribution, InstallationRecord, JavaVersion, PackageRecord, Selector};
use crate::error::WsdkError;
use crate::infrastructure::{
    EnvironmentDelta, MutationLock, StateStore, WsdkPaths, build_java_path,
};

use super::DefaultController;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListStatus {
    Available,
    Installed,
    InstalledDefault,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListRow {
    pub distribution: Distribution,
    pub major: u32,
    pub resolved_version: JavaVersion,
    pub status: ListStatus,
}

pub fn list(
    paths: &WsdkPaths,
    packages: &[PackageRecord],
    default: Option<&Selector>,
) -> Result<Vec<ListRow>, WsdkError> {
    let store = StateStore::new(paths.clone());
    let records = store.load()?;
    for record in &records {
        store.validate_healthy(record)?;
    }
    let mut rows = packages
        .iter()
        .map(|package| {
            let selector = Selector::new(package.distribution, package.java_major)
                .expect("Feed packages have a positive Java major");
            let installed = records.iter().find(|record| record.selector == selector);
            ListRow {
                distribution: package.distribution,
                major: package.java_major,
                resolved_version: installed
                    .map(|record| record.resolved_version.clone())
                    .unwrap_or_else(|| package.resolved_version.clone()),
                status: match installed {
                    Some(_) if default == Some(&selector) => ListStatus::InstalledDefault,
                    Some(_) => ListStatus::Installed,
                    None => ListStatus::Available,
                },
            }
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| (row.distribution, row.major));
    Ok(rows)
}

pub fn use_selector<C: DefaultController>(
    paths: &WsdkPaths,
    selector: &Selector,
    existing_path: &str,
    _defaults: &C,
) -> Result<EnvironmentDelta, WsdkError> {
    let record = healthy_record(paths, selector)?;
    let path = build_java_path(
        existing_path,
        &paths.java_candidates(),
        &record.java_home.join("bin"),
    )?;
    Ok(EnvironmentDelta::java(record.java_home, path))
}

pub fn set_default<C: DefaultController>(
    paths: &WsdkPaths,
    selector: &Selector,
    existing_path: &str,
    defaults: &C,
) -> Result<EnvironmentDelta, WsdkError> {
    let _lock = MutationLock::acquire(paths)?;
    let record = healthy_record(paths, selector)?;
    defaults.set_default(selector, &record.java_home)?;
    let path = build_java_path(
        existing_path,
        &paths.java_candidates(),
        &paths.current().join("bin"),
    )?;
    Ok(EnvironmentDelta::java(paths.current(), path))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionSelection {
    Managed(InstallationRecord),
    External,
    None,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CurrentState {
    pub session: SessionSelection,
    pub default: Option<InstallationRecord>,
}

pub fn current<C: DefaultController>(
    paths: &WsdkPaths,
    java_home: Option<&Path>,
    defaults: &C,
) -> Result<CurrentState, WsdkError> {
    let store = StateStore::new(paths.clone());
    let records = store.load()?;
    let default_selector = defaults.current_default()?;
    let default = default_selector
        .as_ref()
        .and_then(|selector| records.iter().find(|record| &record.selector == selector))
        .cloned();
    let session = match java_home {
        None => SessionSelection::None,
        Some(home) if paths_equal(home, &paths.current()) => default
            .clone()
            .map(SessionSelection::Managed)
            .unwrap_or(SessionSelection::External),
        Some(home) => records
            .iter()
            .find(|record| paths_equal(home, &record.java_home))
            .cloned()
            .map(SessionSelection::Managed)
            .unwrap_or(SessionSelection::External),
    };
    Ok(CurrentState { session, default })
}

pub fn uninstall<C: DefaultController>(
    paths: &WsdkPaths,
    selector: &Selector,
    defaults: &C,
) -> Result<(), WsdkError> {
    let _lock = MutationLock::acquire(paths)?;
    if defaults.current_default()?.as_ref() == Some(selector) {
        return Err(WsdkError::DefaultProtected(format!(
            "Java {selector} is the current default and cannot be uninstalled"
        )));
    }
    let store = StateStore::new(paths.clone());
    let mut records = store.load()?;
    let index = records
        .iter()
        .position(|record| &record.selector == selector)
        .ok_or_else(|| not_installed(selector))?;
    let record = &records[index];
    store.validate_healthy(record)?;
    if !paths_equal(&record.java_home, &paths.candidate(selector)) {
        return Err(WsdkError::Corruption(
            "Refusing to remove an installation outside its candidate slot".to_owned(),
        ));
    }
    fs::remove_dir_all(&record.java_home).map_err(|error| {
        WsdkError::Access(format!(
            "Cannot remove {}: {error}. Close processes using this JDK and retry",
            record.java_home.display()
        ))
    })?;
    records.remove(index);
    store.replace(&records)
}

fn healthy_record(paths: &WsdkPaths, selector: &Selector) -> Result<InstallationRecord, WsdkError> {
    let store = StateStore::new(paths.clone());
    let record = store
        .load()?
        .into_iter()
        .find(|record| &record.selector == selector)
        .ok_or_else(|| not_installed(selector))?;
    store.validate_healthy(&record)?;
    Ok(record)
}

fn not_installed(selector: &Selector) -> WsdkError {
    WsdkError::NotInstalled(format!(
        "Java {selector} is not installed.\nRun: wsdk install java {selector}"
    ))
}

fn paths_equal(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.to_string_lossy().trim_end_matches(['\\', '/']))
}
