use std::fs;
use std::path::Path;
use std::str::FromStr;

use crate::application::DefaultController;
use crate::domain::Selector;
use crate::error::WsdkError;

use super::WsdkPaths;

pub struct JunctionController {
    paths: WsdkPaths,
}

impl JunctionController {
    pub fn new(paths: WsdkPaths) -> Self {
        Self { paths }
    }

    fn validate_target(&self, selector: &Selector, target: &Path) -> Result<(), WsdkError> {
        let expected = self.paths.candidate(selector);
        if !paths_equal(&expected, target) || !target.is_dir() {
            return Err(WsdkError::Corruption(format!(
                "Default target must be the installed candidate directory {}",
                expected.display()
            )));
        }
        Ok(())
    }

    pub fn current_maven_default(&self) -> Result<Option<String>, WsdkError> {
        let current = self.paths.maven_current();
        if fs::symlink_metadata(&current).is_err() {
            return Ok(None);
        }
        let target = junction::get_target(&current).map_err(|e| {
            WsdkError::Corruption(format!("Cannot read current Maven Junction: {e}"))
        })?;
        let selector = target
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| is_maven_selector(n))
            .ok_or_else(|| {
                WsdkError::Corruption("Current Maven Junction has an unmanaged target".to_owned())
            })?;
        if !paths_equal(&target, &self.paths.maven_candidate(selector)) || !target.is_dir() {
            return Err(WsdkError::Corruption(
                "Current Maven Junction has an unmanaged target".to_owned(),
            ));
        }
        Ok(Some(selector.to_owned()))
    }

    pub fn set_maven_default(&self, selector: &str, home: &Path) -> Result<(), WsdkError> {
        if !is_maven_selector(selector)
            || !paths_equal(home, &self.paths.maven_candidate(selector))
            || !home.is_dir()
        {
            return Err(WsdkError::Corruption(
                "Default target must be the installed Maven candidate directory".to_owned(),
            ));
        }
        let current = self.paths.maven_current();
        let temporary = self
            .paths
            .maven_candidates()
            .join(format!(".current.{}.new", std::process::id()));
        let backup = self
            .paths
            .maven_candidates()
            .join(format!(".current.{}.old", std::process::id()));
        cleanup_junction(&temporary);
        cleanup_junction(&backup);
        junction::create(home, &temporary).map_err(|e| {
            WsdkError::Access(format!("Cannot create replacement Maven Junction: {e}"))
        })?;
        let had_current = fs::symlink_metadata(&current).is_ok();
        if had_current {
            if let Err(e) = fs::rename(&current, &backup) {
                cleanup_junction(&temporary);
                return Err(WsdkError::Access(format!(
                    "Cannot preserve current Maven Junction: {e}"
                )));
            }
        }
        if let Err(e) = fs::rename(&temporary, &current) {
            if had_current {
                let _ = fs::rename(&backup, &current);
            }
            cleanup_junction(&temporary);
            return Err(WsdkError::Access(format!(
                "Cannot activate Maven Junction: {e}"
            )));
        }
        if had_current {
            junction::delete(&backup)
                .map_err(|e| WsdkError::Access(format!("Cannot remove old Maven Junction: {e}")))?;
        }
        Ok(())
    }
}

fn is_maven_selector(value: &str) -> bool {
    let mut p = value.split('.');
    p.next()
        .is_some_and(|v| v.parse::<u32>().is_ok_and(|n| n > 0))
        && p.next().is_some_and(|v| v.parse::<u32>().is_ok())
        && p.next().is_none()
}

impl DefaultController for JunctionController {
    fn current_default(&self) -> Result<Option<Selector>, WsdkError> {
        let current = self.paths.current();
        if fs::symlink_metadata(&current).is_err() {
            return Ok(None);
        }
        let target = junction::get_target(&current).map_err(|error| {
            WsdkError::Corruption(format!("Cannot read current Java Junction: {error}"))
        })?;
        let selector = target
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| Selector::from_str(name).ok())
            .ok_or_else(|| {
                WsdkError::Corruption("Current Java Junction has an unmanaged target".to_owned())
            })?;
        self.validate_target(&selector, &target)?;
        Ok(Some(selector))
    }

    fn set_default(&self, selector: &Selector, java_home: &Path) -> Result<(), WsdkError> {
        self.paths.ensure_layout()?;
        self.validate_target(selector, java_home)?;
        let current = self.paths.current();
        let temporary = self
            .paths
            .java_candidates()
            .join(format!(".current.{}.new", std::process::id()));
        let backup = self
            .paths
            .java_candidates()
            .join(format!(".current.{}.old", std::process::id()));
        cleanup_junction(&temporary);
        cleanup_junction(&backup);
        junction::create(java_home, &temporary).map_err(|error| {
            WsdkError::Access(format!("Cannot create replacement Java Junction: {error}"))
        })?;

        let had_current = fs::symlink_metadata(&current).is_ok();
        if had_current {
            if let Err(error) = fs::rename(&current, &backup) {
                cleanup_junction(&temporary);
                return Err(WsdkError::Access(format!(
                    "Cannot preserve current Java Junction: {error}"
                )));
            }
        }
        if let Err(error) = fs::rename(&temporary, &current) {
            if had_current {
                let _ = fs::rename(&backup, &current);
            }
            cleanup_junction(&temporary);
            return Err(WsdkError::Access(format!(
                "Cannot activate Java Junction: {error}"
            )));
        }
        if had_current {
            junction::delete(&backup).map_err(|error| {
                WsdkError::Access(format!("Cannot remove old Java Junction: {error}"))
            })?;
        }
        Ok(())
    }
}

fn cleanup_junction(path: &Path) {
    if fs::symlink_metadata(path).is_ok() {
        let _ = junction::delete(path);
    }
}

fn paths_equal(left: &Path, right: &Path) -> bool {
    left.to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .eq_ignore_ascii_case(right.to_string_lossy().trim_end_matches(['\\', '/']))
}
