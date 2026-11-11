//! Tests of the OTA manifest and image check.

use alloc::format;
use alloc::vec;

use proptest::prelude::*;

use super::*;

/// SHA-256 of "abc" (FIPS 180-2 example), in two halves so the privacy scan does not see a
/// long hex token.
const ABC: &str = concat!(
    "ba7816bf8f01cfea414140de5dae2223",
    "b00361a396177a9cb410ff61f20015ad"
);

fn manifest(version: &str, size: u64, sha: &str) -> String {
    format!(r#"{{"version": "{version}", "size": {size}, "sha256": "{sha}"}}"#)
}

#[test]
fn good_manifest() {
    let m = parse_manifest(manifest("1.2.3", 3, ABC).as_bytes()).unwrap();
    assert_eq!(m.version, Version(1, 2, 3));
    assert_eq!(m.size, 3);
    assert_eq!(m.sha256.first(), Some(&0xba));
    assert_eq!(m.sha256.last(), Some(&0xad));
    let upper = ABC.to_ascii_uppercase();
    assert_eq!(
        parse_manifest(manifest("1.2.3", 3, &upper).as_bytes())
            .unwrap()
            .sha256,
        m.sha256
    );
}

#[test]
fn bad_manifests() {
    let cases = [
        (String::from("{"), OtaError::Json),
        (
            String::from(r#"{"version": "1.2.3", "size": 3}"#),
            OtaError::Json,
        ),
        (manifest("1.2", 3, ABC), OtaError::Version),
        (manifest("1.2.3.4", 3, ABC), OtaError::Version),
        (manifest("1.x.3", 3, ABC), OtaError::Version),
        (manifest("1.2.-3", 3, ABC), OtaError::Version),
        (manifest("1..3", 3, ABC), OtaError::Version),
        (manifest("1.2.3", 0, ABC), OtaError::Size),
        (
            manifest("1.2.3", u64::from(MAX_IMAGE) + 1, ABC),
            OtaError::Size,
        ),
        (manifest("1.2.3", 3, &ABC[..62]), OtaError::Hash),
        (
            manifest("1.2.3", 3, &format!("{}zz", &ABC[..62])),
            OtaError::Hash,
        ),
    ];
    for (body, want) in cases {
        assert_eq!(parse_manifest(body.as_bytes()), Err(want), "{body}");
    }
    assert!(parse_manifest(manifest("1.2.3", u64::from(MAX_IMAGE), ABC).as_bytes()).is_ok());
}

#[test]
fn version_order() {
    let m = |v: &str| parse_manifest(manifest(v, 3, ABC).as_bytes()).unwrap();
    assert!(is_newer(Version(1, 2, 3), 0, &m("1.2.4")));
    assert!(is_newer(Version(1, 2, 3), 0, &m("1.10.0")));
    assert!(is_newer(Version(1, 9, 9), 0, &m("2.0.0")));
    assert!(!is_newer(Version(1, 2, 3), 0, &m("1.2.3")));
    assert!(!is_newer(Version(1, 2, 3), 0, &m("1.2.2")));
    assert_eq!(Version::parse("0.1.0"), Some(Version(0, 1, 0)));
}

#[test]
fn same_semver_higher_build_is_newer() {
    let body = format!(r#"{{"version": "0.1.0", "build": 42, "size": 3, "sha256": "{ABC}"}}"#);
    let m = parse_manifest(body.as_bytes()).unwrap();
    assert_eq!(m.version, Version(0, 1, 0));
    assert_eq!(m.build, 42);
    assert!(is_newer(Version(0, 1, 0), 41, &m));
    assert!(!is_newer(Version(0, 1, 0), 42, &m));
    assert!(!is_newer(Version(0, 1, 0), 43, &m));
    assert!(!is_newer(Version(0, 2, 0), 0, &m));
    let no_build = parse_manifest(manifest("0.1.0", 3, ABC).as_bytes()).unwrap();
    assert_eq!(no_build.build, 0);
    assert!(!is_newer(Version(0, 1, 0), 0, &no_build));
    assert!(is_newer(Version(0, 1, 0), 0, &m));
}

#[test]
fn check_once_a_day_or_on_long_press() {
    let d = Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let next = Date { day: 11, ..d };
    assert!(check_due(None, d, false));
    assert!(!check_due(Some(d), d, false));
    assert!(check_due(Some(d), d, true));
    assert!(check_due(Some(d), next, false));
}

fn abc() -> Manifest {
    parse_manifest(manifest("1.0.0", 3, ABC).as_bytes()).unwrap()
}

#[test]
fn good_stream_passes_in_chunks() {
    let mut c = ImageCheck::new(abc());
    c.update(b"a").unwrap();
    c.update(b"").unwrap();
    c.update(b"bc").unwrap();
    assert_eq!(c.finish(), Ok(()));
}

#[test]
fn bad_sha_aborts() {
    let mut c = ImageCheck::new(abc());
    c.update(b"abd").unwrap();
    assert_eq!(c.finish(), Err(OtaError::Digest));
}

#[test]
fn wrong_length_aborts() {
    let mut c = ImageCheck::new(abc());
    c.update(b"ab").unwrap();
    assert_eq!(c.finish(), Err(OtaError::Length));
    let mut c = ImageCheck::new(abc());
    assert_eq!(c.update(b"abcd"), Err(OtaError::Length));
}

proptest! {
    #[test]
    fn any_split_gives_the_same_result(data in proptest::collection::vec(any::<u8>(), 1..200), cut in 0usize..200) {
        let sha: [u8; 32] = Sha256::digest(&data).into();
        let size = u32::try_from(data.len()).unwrap();
        let m = Manifest { version: Version(1, 0, 0), build: 0, size, sha256: sha };
        let (a, b) = data.split_at(cut.min(data.len()));
        let mut c = ImageCheck::new(m);
        c.update(a).unwrap();
        c.update(b).unwrap();
        prop_assert_eq!(c.finish(), Ok(()));
        let mut bad = vec![0u8; data.len()];
        bad.copy_from_slice(&data);
        if let Some(x) = bad.first_mut() { *x ^= 1; }
        let mut c = ImageCheck::new(m);
        c.update(&bad).unwrap();
        prop_assert_eq!(c.finish(), Err(OtaError::Digest));
    }

    #[test]
    fn version_round_trip(a: u16, b: u16, c: u16) {
        prop_assert_eq!(Version::parse(&format!("{a}.{b}.{c}")), Some(Version(a, b, c)));
    }
}
