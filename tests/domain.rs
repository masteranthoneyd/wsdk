use std::str::FromStr;

use wsdk::domain::{Distribution, JavaVersion, Selector};

#[test]
fn distribution_ids_are_an_explicit_allowlist() {
    let ids = [
        "temurin",
        "microsoft",
        "corretto",
        "zulu",
        "liberica",
        "openjdk",
        "graalvm-community",
    ];

    for id in ids {
        assert_eq!(Distribution::from_id(id).unwrap().id(), id);
    }
    for excluded in ["oracle", "oracle-graalvm", "jbr", "liberica-full"] {
        assert!(Distribution::from_id(excluded).is_none());
    }
}

#[test]
fn selector_matches_hyphenated_distribution_before_major() {
    let selector = Selector::from_str("graalvm-community-21").unwrap();
    assert_eq!(selector.distribution(), Distribution::GraalVmCommunity);
    assert_eq!(selector.major(), 21);
    assert_eq!(selector.to_string(), "graalvm-community-21");
}

#[test]
fn selector_rejects_unknown_or_non_positive_major() {
    for invalid in [
        "oracle-21",
        "temurin",
        "temurin-",
        "temurin-zero",
        "temurin-0",
        "temurin--1",
    ] {
        assert!(Selector::from_str(invalid).is_err(), "accepted {invalid}");
    }
}

#[test]
fn java_versions_use_numeric_not_lexical_ordering() {
    let v9 = JavaVersion::from_str("21.0.9+10").unwrap();
    let v10 = JavaVersion::from_str("21.0.10+1").unwrap();
    assert!(v10 > v9);

    let low_build = JavaVersion::from_str("17.0.12+7").unwrap();
    let high_build = JavaVersion::from_str("17.0.12+10").unwrap();
    assert!(high_build > low_build);
}

#[test]
fn java_versions_support_legacy_update_notation() {
    let old = JavaVersion::from_str("8u442-b06").unwrap();
    let new = JavaVersion::from_str("8u452-b09").unwrap();
    assert!(new > old);
    assert_eq!(new.major(), 8);
    assert_eq!(JavaVersion::from_str("1.8.0_492").unwrap().major(), 8);
}

#[test]
fn java_version_rejects_strings_without_numeric_components() {
    for invalid in ["", "latest", "21.preview"] {
        assert!(JavaVersion::from_str(invalid).is_err());
    }
}

#[test]
fn java_version_equality_is_consistent_with_ordering() {
    let concise = JavaVersion::from_str("21.0.8").unwrap();
    let explicit_zero_build = JavaVersion::from_str("21.0.8+0").unwrap();
    assert_eq!(concise.cmp(&explicit_zero_build), std::cmp::Ordering::Equal);
    assert_eq!(concise, explicit_zero_build);
}
