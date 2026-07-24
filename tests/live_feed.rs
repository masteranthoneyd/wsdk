use wsdk::domain::Distribution;
use wsdk::infrastructure::{FeedFetcher, HttpFeedFetcher};
use wsdk::provider::jetbrains::{FEED_URL, parse_packages};

#[test]
#[ignore = "requires public network access and is not part of routine tests"]
fn current_public_feed_remains_compatible() {
    let bytes = HttpFeedFetcher::new(FEED_URL).unwrap().fetch().unwrap();
    let packages = parse_packages(&bytes).unwrap();
    assert!(!packages.is_empty());
    assert!(packages
        .iter()
        .any(|package| package.distribution == Distribution::Temurin && package.java_major == 8));
}
