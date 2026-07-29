use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::Selector;
use crate::error::WsdkError;

#[derive(Clone, Debug)]
pub struct WsdkPaths {
    root: PathBuf,
}

impl WsdkPaths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn for_current_user() -> Result<Self, WsdkError> {
        let profile = std::env::var_os("USERPROFILE").ok_or_else(|| {
            WsdkError::Access("USERPROFILE is unavailable; cannot locate .wsdk".to_owned())
        })?;
        Ok(Self::new(PathBuf::from(profile).join(".wsdk")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    pub fn shell(&self) -> PathBuf {
        self.root.join("shell")
    }

    pub fn java_candidates(&self) -> PathBuf {
        self.root.join("candidates").join("java")
    }

    pub fn maven_candidates(&self) -> PathBuf {
        self.root.join("candidates").join("maven")
    }

    pub fn maven_candidate(&self, selector: &str) -> PathBuf {
        self.maven_candidates().join(selector)
    }

    pub fn maven_current(&self) -> PathBuf {
        self.maven_candidates().join("current")
    }

    pub fn maven_installations_file(&self) -> PathBuf {
        self.state().join("maven-installations.json")
    }

    pub fn archives(&self) -> PathBuf {
        self.root.join("archives")
    }

    pub fn metadata(&self) -> PathBuf {
        self.root.join("metadata")
    }

    pub fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    pub fn hooks(&self) -> PathBuf {
        self.root.join("hooks")
    }

    pub fn java_hooks(&self) -> PathBuf {
        self.hooks().join("java")
    }

    pub fn tmp(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn installations_file(&self) -> PathBuf {
        self.state().join("installations.json")
    }

    pub fn lock_file(&self) -> PathBuf {
        self.state().join("mutation.lock")
    }

    pub fn candidate(&self, selector: &Selector) -> PathBuf {
        self.java_candidates().join(selector.to_string())
    }

    pub fn current(&self) -> PathBuf {
        self.java_candidates().join("current")
    }

    pub fn ensure_layout(&self) -> Result<(), WsdkError> {
        for directory in [
            self.bin(),
            self.shell(),
            self.java_candidates(),
            self.maven_candidates(),
            self.archives(),
            self.metadata(),
            self.state(),
            self.logs(),
            self.java_hooks(),
            self.tmp(),
        ] {
            fs::create_dir_all(&directory).map_err(|error| {
                WsdkError::Access(format!("Cannot create {}: {error}", directory.display()))
            })?;
        }
        Ok(())
    }

    pub fn cleanup_stale_artifacts(&self) -> Result<(), WsdkError> {
        let tmp = self.tmp();
        if !tmp.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(&tmp).map_err(access_error)? {
            let entry = entry.map_err(access_error)?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !(name.ends_with(".partial") || name.ends_with(".staging")) {
                continue;
            }
            let path = entry.path();
            if path.parent() != Some(tmp.as_path()) {
                return Err(WsdkError::Access(
                    "Refusing to clean an unresolved path".to_owned(),
                ));
            }
            let metadata = fs::symlink_metadata(&path).map_err(access_error)?;
            if metadata.file_type().is_symlink() {
                return Err(WsdkError::Access(format!(
                    "Refusing to follow temporary link {}",
                    path.display()
                )));
            }
            if metadata.is_dir() {
                fs::remove_dir_all(&path).map_err(access_error)?;
            } else {
                fs::remove_file(&path).map_err(access_error)?;
            }
        }
        Ok(())
    }
}

fn access_error(error: std::io::Error) -> WsdkError {
    WsdkError::Access(error.to_string())
}
