use std::fs::{File, OpenOptions};

use fs2::FileExt;

use crate::error::WsdkError;

use super::WsdkPaths;

pub struct MutationLock {
    file: File,
}

impl MutationLock {
    pub fn acquire(paths: &WsdkPaths) -> Result<Self, WsdkError> {
        paths.ensure_layout()?;
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(paths.lock_file())
            .map_err(|error| WsdkError::Access(format!("Cannot open wsdk lock: {error}")))?;
        file.try_lock_exclusive().map_err(|_| {
            WsdkError::LockBusy("Another wsdk mutation is already in progress".to_owned())
        })?;
        Ok(Self { file })
    }
}

impl Drop for MutationLock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.file);
    }
}
