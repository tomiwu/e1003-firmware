#[cfg(test)]
mod tests;

use alloc::string::String;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::contract::Date;

pub const MAX_IMAGE: u32 = 4 * 1024 * 1024;
pub const MANIFEST: &str = "e1003-fw.json";
pub const IMAGE: &str = "e1003-fw.bin";
pub const MAX_MANIFEST: usize = 1024;

/// A version `major.minor.patch`. Order is numeric, field by field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u16, pub u16, pub u16);

impl Version {
    /// Parses `1.2.3`. No pre-release or build parts.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|p| {
            (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse::<u16>().ok())
                .flatten()
        });
        let v = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(v)
    }
}

/// The checked manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub version: Version,
    pub build: u32,
    pub size: u32,
    pub sha256: [u8; 32],
}

/// Why an update does not go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtaError {
    Json,
    Version,
    Size,
    Hash,
    Length,
    Digest,
}

#[derive(Deserialize)]
struct RawManifest {
    version: String,
    #[serde(default)]
    build: u32,
    size: u64,
    sha256: String,
}

/// Parses and checks a manifest body.
///
/// # Errors
/// See [`OtaError`].
pub fn parse_manifest(body: &[u8]) -> Result<Manifest, OtaError> {
    let raw: RawManifest = serde_json::from_slice(body).map_err(|_| OtaError::Json)?;
    let version = Version::parse(&raw.version).ok_or(OtaError::Version)?;
    let size = u32::try_from(raw.size)
        .ok()
        .filter(|s| (1..=MAX_IMAGE).contains(s))
        .ok_or(OtaError::Size)?;
    let sha256 = parse_hex32(&raw.sha256).ok_or(OtaError::Hash)?;
    Ok(Manifest {
        version,
        build: raw.build,
        size,
        sha256,
    })
}

fn parse_hex32(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    let (pairs, _) = bytes.as_chunks::<2>();
    for (slot, &[h, l]) in out.iter_mut().zip(pairs) {
        let hi = char::from(h).to_digit(16)?;
        let lo = char::from(l).to_digit(16)?;
        *slot = u8::try_from(hi * 16 + lo).ok()?;
    }
    Some(out)
}

/// True when the manifest is newer than the running image: higher semver, or the same
/// semver with a higher build number (issue 139).
#[must_use]
pub fn is_newer(running: Version, running_build: u32, manifest: &Manifest) -> bool {
    (manifest.version, manifest.build) > (running, running_build)
}

/// True when an OTA check is due: on a long Refresh press, or once per local day.
#[must_use]
pub fn check_due(last_check: Option<Date>, today: Date, long_press: bool) -> bool {
    long_press || last_check != Some(today)
}

/// Counts and hashes the image stream.
#[derive(Debug, Clone)]
pub struct ImageCheck {
    expected: Manifest,
    seen: u64,
    hasher: Sha256,
}

impl ImageCheck {
    /// Starts a check for `manifest`.
    #[must_use]
    pub fn new(manifest: Manifest) -> Self {
        Self {
            expected: manifest,
            seen: 0,
            hasher: Sha256::new(),
        }
    }

    /// Adds a chunk. Fails as soon as the stream is longer than the manifest size.
    ///
    /// # Errors
    /// [`OtaError::Length`] for too many bytes.
    pub fn update(&mut self, chunk: &[u8]) -> Result<(), OtaError> {
        self.seen += chunk.len() as u64;
        if self.seen > u64::from(self.expected.size) {
            return Err(OtaError::Length);
        }
        self.hasher.update(chunk);
        Ok(())
    }

    /// Ends the check.
    ///
    /// # Errors
    /// [`OtaError::Length`] for too few bytes, [`OtaError::Digest`] for another hash.
    pub fn finish(self) -> Result<(), OtaError> {
        if self.seen != u64::from(self.expected.size) {
            return Err(OtaError::Length);
        }
        let digest: [u8; 32] = self.hasher.finalize().into();
        if digest == self.expected.sha256 {
            Ok(())
        } else {
            Err(OtaError::Digest)
        }
    }
}
