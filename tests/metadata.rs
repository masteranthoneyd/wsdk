use std::fs;

use tempfile::TempDir;
use wsdk::error::WsdkError;
use wsdk::infrastructure::{FeedFetcher, MetadataService, MetadataSource, WsdkPaths};

const VALID: &[u8] = include_bytes!("../src/provider/jetbrains/fixtures/eligible.json");

struct FakeFetcher(Result<Vec<u8>, &'static str>);

impl FeedFetcher for FakeFetcher {
    fn fetch(&self) -> Result<Vec<u8>, WsdkError> {
        self.0
            .clone()
            .map_err(|message| WsdkError::Metadata(message.to_owned()))
    }
}

#[test]
fn validated_online_metadata_atomically_replaces_cache() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    let result = MetadataService::new(paths.clone(), FakeFetcher(Ok(VALID.to_vec())))
        .load()
        .unwrap();
    assert_eq!(result.source, MetadataSource::Online);
    assert_eq!(result.packages.len(), 8);
    assert_eq!(fs::read(paths.metadata().join("jdks.json")).unwrap(), VALID);
}

#[test]
fn malformed_online_metadata_never_overwrites_valid_cache() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    let cache = paths.metadata().join("jdks.json");
    fs::write(&cache, VALID).unwrap();

    let result = MetadataService::new(paths, FakeFetcher(Ok(b"malformed".to_vec())))
        .load()
        .unwrap();
    assert_eq!(result.source, MetadataSource::Cached);
    assert_eq!(fs::read(cache).unwrap(), VALID);
}

#[test]
fn network_failure_uses_valid_cache_and_reports_cached_source() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    paths.ensure_layout().unwrap();
    fs::write(paths.metadata().join("jdks.json"), VALID).unwrap();

    let result = MetadataService::new(paths, FakeFetcher(Err("offline")))
        .load()
        .unwrap();
    assert_eq!(result.source, MetadataSource::Cached);
}

#[test]
fn missing_or_corrupt_cache_keeps_online_failure_actionable() {
    let temp = TempDir::new().unwrap();
    let paths = WsdkPaths::new(temp.path().join(".wsdk"));
    assert!(
        MetadataService::new(paths.clone(), FakeFetcher(Err("offline")))
            .load()
            .is_err()
    );
    paths.ensure_layout().unwrap();
    fs::write(paths.metadata().join("jdks.json"), b"corrupt").unwrap();
    assert!(
        MetadataService::new(paths, FakeFetcher(Err("offline")))
            .load()
            .is_err()
    );
}

#[test]
fn http_fetcher_rejects_non_https_feed_urls() {
    assert!(wsdk::infrastructure::HttpFeedFetcher::new("http://example.invalid/feed").is_err());
}
