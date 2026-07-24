use wsdk::domain::Distribution;
use wsdk::provider::jetbrains::parse_packages;

#[test]
fn maps_only_explicitly_supported_windows_x64_ga_zip_packages() {
    let packages = parse_packages(include_bytes!(
        "../src/provider/jetbrains/fixtures/eligible.json"
    ))
    .unwrap();

    assert_eq!(packages.len(), 8);
    assert!(Distribution::ALL.iter().all(|distribution| {
        packages
            .iter()
            .any(|package| package.distribution == *distribution)
    }));
    assert!(packages.iter().all(|package| {
        package.os == "windows"
            && package.architecture == "x86_64"
            && package.archive_type == "zip"
            && !package.preview
            && package.download_url.starts_with("https://")
            && package.sha256.len() == 64
    }));
}

#[test]
fn maps_legacy_feed_name_to_java_8_selector_semantics() {
    let packages = parse_packages(include_bytes!(
        "../src/provider/jetbrains/fixtures/eligible.json"
    ))
    .unwrap();
    let java8 = packages
        .iter()
        .find(|package| package.distribution == Distribution::Temurin && package.java_major == 8)
        .unwrap();
    assert_eq!(java8.resolved_version.major(), 8);
    assert_eq!(java8.install_folder_name, "temurin-8");
}

#[test]
fn excludes_unlisted_products_platforms_and_preview_builds() {
    let packages = parse_packages(include_bytes!(
        "../src/provider/jetbrains/fixtures/excluded.json"
    ))
    .unwrap();
    assert!(packages.is_empty());
}

#[test]
fn chooses_highest_parsed_version_for_each_distribution_and_major() {
    let packages = parse_packages(include_bytes!(
        "../src/provider/jetbrains/fixtures/eligible.json"
    ))
    .unwrap();
    let temurin = packages
        .iter()
        .find(|package| package.distribution == Distribution::Temurin && package.java_major == 21)
        .unwrap();
    assert_eq!(temurin.resolved_version.to_string(), "21.0.10+1");
}

#[test]
fn rejects_malformed_or_security_incomplete_feed_data() {
    assert!(
        parse_packages(include_bytes!(
            "../src/provider/jetbrains/fixtures/malformed.json"
        ))
        .is_err()
    );
}
