use std::fs::{self, File};
use std::io::Write;

use crate::domain::PackageRecord;
use crate::error::WsdkError;
use crate::provider::jetbrains::parse_packages;

use super::{FeedFetcher, WsdkPaths};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MetadataSource {
    Online,
    Cached,
}

#[derive(Clone, Debug)]
pub struct MetadataResult {
    pub packages: Vec<PackageRecord>,
    pub source: MetadataSource,
}

pub struct MetadataService<F> {
    paths: WsdkPaths,
    fetcher: F,
}

impl<F: FeedFetcher> MetadataService<F> {
    pub fn new(paths: WsdkPaths, fetcher: F) -> Self {
        Self { paths, fetcher }
    }

    pub fn load(&self) -> Result<MetadataResult, WsdkError> {
        self.paths.ensure_layout()?;
        let online = self
            .fetcher
            .fetch()
            .and_then(|bytes| parse_packages(&bytes).map(|packages| (bytes, packages)));
        match online {
            Ok((bytes, packages)) => {
                self.replace_cache(&bytes)?;
                Ok(MetadataResult {
                    packages,
                    source: MetadataSource::Online,
                })
            }
            Err(online_error) => match self.load_cache() {
                Ok(packages) => Ok(MetadataResult {
                    packages,
                    source: MetadataSource::Cached,
                }),
                Err(cache_error) => Err(WsdkError::Metadata(format!(
                    "{online_error}. No usable metadata cache: {cache_error}"
                ))),
            },
        }
    }

    fn cache_file(&self) -> std::path::PathBuf {
        self.paths.metadata().join("jdks.json")
    }

    fn load_cache(&self) -> Result<Vec<PackageRecord>, WsdkError> {
        let bytes = fs::read(self.cache_file())
            .map_err(|error| WsdkError::Metadata(format!("Cannot read metadata cache: {error}")))?;
        parse_packages(&bytes)
    }

    fn replace_cache(&self, bytes: &[u8]) -> Result<(), WsdkError> {
        let cache = self.cache_file();
        let temporary = cache.with_extension(format!("json.{}.tmp", std::process::id()));
        let mut file = File::create(&temporary)
            .map_err(|error| WsdkError::Access(format!("Cannot write metadata cache: {error}")))?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|error| WsdkError::Access(format!("Cannot write metadata cache: {error}")))?;
        drop(file);
        if cache.exists() {
            let backup = cache.with_extension(format!("json.{}.bak", std::process::id()));
            fs::rename(&cache, &backup).map_err(|error| {
                WsdkError::Access(format!("Cannot replace metadata cache: {error}"))
            })?;
            if let Err(error) = fs::rename(&temporary, &cache) {
                let _ = fs::rename(&backup, &cache);
                return Err(WsdkError::Access(format!(
                    "Cannot replace metadata cache: {error}"
                )));
            }
            fs::remove_file(backup).map_err(|error| {
                WsdkError::Access(format!("Cannot replace metadata cache: {error}"))
            })?;
        } else {
            fs::rename(temporary, cache).map_err(|error| {
                WsdkError::Access(format!("Cannot replace metadata cache: {error}"))
            })?;
        }
        Ok(())
    }
}
