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
