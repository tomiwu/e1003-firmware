//! `xtask release <image.bin> <version> [build]`: writes the OTA manifest `e1003-fw.json`
//! next to the image (issue 025, build number in issue 139). The firmware reads it with
//! `e1003_core::ota::parse_manifest`.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use e1003_core::ota::{self, Version};
use sha2::{Digest, Sha256};

/// Resolves the build number: explicit arg, else `E1003_BUILD`, else `git rev-list --count HEAD`,
/// else 0. Same rules as `fw/e1003-fw/build.rs` (kept separate: that file is a build script).
#[must_use]
pub fn resolve_build(explicit: Option<u32>) -> u32 {
    if let Some(n) = explicit {
        return n;
    }
    if let Ok(v) = std::env::var("E1003_BUILD")
        && let Ok(n) = v.trim().parse::<u32>()
    {
        return n;
    }
    git_build_count().unwrap_or(0)
}

fn git_build_count() -> Option<u32> {
    let out = Command::new("git")
        .args(["rev-list", "--count", "HEAD"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}

/// The manifest JSON for `image` with `version` and `build`.
///
/// # Errors
/// Bad version text, or an image that is empty or larger than [`ota::MAX_IMAGE`].
pub fn manifest_json(version: &str, build: u32, image: &[u8]) -> Result<String, String> {
    let v = Version::parse(version).ok_or_else(|| format!("bad version {version:?}"))?;
    let size = u32::try_from(image.len())
        .ok()
        .filter(|s| (1..=ota::MAX_IMAGE).contains(s))
        .ok_or_else(|| format!("image size {} B not in 1..={}", image.len(), ota::MAX_IMAGE))?;
    let digest = Sha256::digest(image);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    Ok(format!(
        "{{\"version\": \"{}.{}.{}\", \"build\": {build}, \"size\": {size}, \"sha256\": \"{hex}\"}}\n",
        v.0, v.1, v.2
    ))
}

/// Reads the image and writes `e1003-fw.json` in the same folder.
///
/// # Errors
/// I/O errors and the errors of [`manifest_json`].
pub fn run(image: &Path, version: &str, build: Option<u32>) -> Result<String, String> {
    let bytes = std::fs::read(image).map_err(|e| format!("{}: {e}", image.display()))?;
    let build = resolve_build(build);
    let json = manifest_json(version, build, &bytes)?;
    let out = image.with_file_name(ota::MANIFEST);
    std::fs::write(&out, &json).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("wrote {}: {}", out.display(), json.trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_round_trips_through_core() {
        let image = b"invented image bytes";
        let json = manifest_json("1.2.3", 7, image).expect("valid");
        let m = ota::parse_manifest(json.as_bytes()).expect("core parses it");
        assert_eq!(m.version, Version(1, 2, 3));
        assert_eq!(m.build, 7);
        assert_eq!(m.size, 20);
        let mut check = ota::ImageCheck::new(m);
        check.update(image).expect("length");
        assert_eq!(check.finish(), Ok(()));
        assert!(ota::is_newer(Version(1, 2, 3), 6, &m));
        assert!(!ota::is_newer(Version(1, 2, 3), 7, &m));
    }

    #[test]
    fn bad_input_is_refused() {
        assert!(manifest_json("1.2", 1, b"x").is_err());
        assert!(manifest_json("1.2.3", 1, b"").is_err());
    }

    #[test]
    fn resolve_build_prefers_explicit() {
        assert_eq!(resolve_build(Some(99)), 99);
    }

    #[test]
    fn run_writes_next_to_image() {
        let dir = std::env::temp_dir().join(format!("xtask-release-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let image = dir.join(ota::IMAGE);
        std::fs::write(&image, b"abc").expect("write");
        assert!(run(&image, "0.1.0", Some(12)).is_ok());
        let json = std::fs::read(dir.join(ota::MANIFEST)).expect("manifest");
        let m = ota::parse_manifest(&json).expect("parse");
        assert_eq!(m.build, 12);
        assert!(run(&dir.join("missing.bin"), "0.1.0", Some(1)).is_err());
        std::fs::remove_dir_all(&dir).expect("clean");
    }
}
