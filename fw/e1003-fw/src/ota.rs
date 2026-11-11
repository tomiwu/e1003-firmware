//! OTA pull (issue 025, ADR 0007; forced check and build number in issue 139). Once per local
//! day and on a long Refresh press: GET `<ota_base>/e1003-fw.json` with the Bearer token, and
//! when the version or the build is newer, stream `<ota_base>/e1003-fw.bin` into the next slot
//! with `EspOta`. The core [`ImageCheck`] counts and hashes the stream. On any error the update
//! is aborted and the running slot stays. On success the chip reboots into the new slot; the
//! bootloader rolls back unless that image calls [`mark_valid`] after one good cycle.

use std::fmt;

use e1003_core::contract::Date;
use e1003_core::ota::{self, ImageCheck, Manifest, OtaError, Version};
use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::ota::EspOta;
use esp_idf_svc::sys::EspError;

use crate::wifi_config;

/// NVS key (namespace [`wifi_config::NAMESPACE`]) of the OTA base URL, `http://host:port/path`.
pub const KEY_OTA_BASE: &str = "ota_base";
/// NVS key of the OTA Bearer token. The token never goes into a log line.
pub const KEY_OTA_TOKEN: &str = "ota_token";
/// Longest token, in bytes.
const MAX_TOKEN: usize = 128;
/// NVS namespace and key of the last check day (`YYYYMMDD`).
const KEPT_NAMESPACE: &str = "kept";
const KEY_LAST_CHECK: &str = "ota_day";
/// Longest wait for one OTA GET, in seconds. The image is large, so more than the data GET.
const TIMEOUT_S: u64 = 60;

/// Why an OTA pull stopped.
#[derive(Debug)]
pub enum PullError {
    /// No valid `ota_base` or `ota_token` in NVS.
    NotSet,
    /// HTTP connection, request or read failed.
    Http,
    /// The server sent another status than 200.
    Status(u16),
    /// The manifest or the image failed the core checks.
    Check(OtaError),
    /// `EspOta` failed.
    Flash(EspError),
}

impl fmt::Display for PullError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSet => write!(f, "no valid {KEY_OTA_BASE}/{KEY_OTA_TOKEN} in NVS"),
            Self::Http => write!(f, "http error"),
            Self::Status(s) => write!(f, "http status {s}"),
            Self::Check(e) => write!(f, "check failed: {e:?}"),
            Self::Flash(e) => write!(f, "ota flash: {e}"),
        }
    }
}

/// The result of a pull that did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pulled {
    /// The server has no newer version.
    UpToDate,
    /// The new image is in the next slot and is the boot slot. Reboot to use it.
    Ready(Version),
}

/// The version of the running image.
#[must_use]
pub fn running_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version(0, 0, 0))
}

/// The build number of the running image (`E1003_BUILD` from `build.rs`, issue 139).
#[must_use]
pub fn running_build() -> u32 {
    env!("E1003_BUILD").parse().unwrap_or(0)
}

/// True when a check is due today. Without NVS: no check.
#[must_use]
pub fn due(nvs: &EspDefaultNvsPartition, today: Date, long_press: bool) -> bool {
    let last = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, true)
        .ok()
        .and_then(|s| s.get_u32(KEY_LAST_CHECK).ok().flatten())
        .and_then(day_from_u32);
    ota::check_due(last, today, long_press)
}

/// Keeps `today` as the last check day.
///
/// # Errors
/// NVS error.
pub fn set_checked(nvs: &EspDefaultNvsPartition, today: Date) -> Result<(), EspError> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, true)?;
    store.set_u32(KEY_LAST_CHECK, day_to_u32(today))
}

fn day_to_u32(d: Date) -> u32 {
    u32::from(d.year) * 10_000 + u32::from(d.month) * 100 + u32::from(d.day)
}

fn day_from_u32(v: u32) -> Option<Date> {
    Some(Date {
        year: u16::try_from(v / 10_000).ok()?,
        month: u8::try_from(v / 100 % 100).ok()?,
        day: u8::try_from(v % 100).ok()?,
    })
}

/// Marks the running slot valid, so the bootloader does not roll back. Call after one good cycle.
///
/// # Errors
/// `EspOta` error.
pub fn mark_valid() -> Result<(), EspError> {
    EspOta::new()?.mark_running_slot_valid()
}

/// The OTA settings from NVS: base URL and token.
fn settings(nvs: &EspDefaultNvsPartition) -> Option<(String, String)> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), wifi_config::NAMESPACE, false).ok()?;
    let mut base_buf = [0u8; wifi_config::MAX_SERVER_URL + 1];
    let base = store.get_str(KEY_OTA_BASE, &mut base_buf).ok()??;
    let mut token_buf = [0u8; MAX_TOKEN + 1];
    let token = store.get_str(KEY_OTA_TOKEN, &mut token_buf).ok()??;
    let token_ok = !token.is_empty() && token.bytes().all(|b| b.is_ascii_graphic());
    (wifi_config::server_url_ok(base) && token_ok)
        .then(|| (base.trim_end_matches('/').to_owned(), token.to_owned()))
}

/// Opens a GET with the Bearer token and checks for status 200.
fn open(url: &str, token: &str) -> Result<EspHttpConnection, PullError> {
    let config = Configuration {
        timeout: Some(std::time::Duration::from_secs(TIMEOUT_S)),
        ..Configuration::default()
    };
    let mut conn = EspHttpConnection::new(&config).map_err(|_| PullError::Http)?;
    let auth = format!("Bearer {token}");
    conn.initiate_request(Method::Get, url, &[("Authorization", auth.as_str())])
        .map_err(|_| PullError::Http)?;
    conn.initiate_response().map_err(|_| PullError::Http)?;
    match conn.status() {
        200 => Ok(conn),
        s => Err(PullError::Status(s)),
    }
}

fn get_manifest(base: &str, token: &str) -> Result<Manifest, PullError> {
    let mut conn = open(&format!("{base}/{}", ota::MANIFEST), token)?;
    let mut body = Vec::with_capacity(256);
    let mut chunk = [0u8; 256];
    loop {
        let n = conn.read(&mut chunk).map_err(|_| PullError::Http)?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(chunk.get(..n).unwrap_or_default());
        if body.len() > ota::MAX_MANIFEST {
            return Err(PullError::Check(OtaError::Json));
        }
    }
    ota::parse_manifest(&body).map_err(PullError::Check)
}

/// Checks the server and, when it has a newer version, writes it into the next slot.
///
/// # Errors
/// See [`PullError`]. On every error the update is aborted and the running slot stays.
pub fn pull(nvs: &EspDefaultNvsPartition) -> Result<Pulled, PullError> {
    let (base, token) = settings(nvs).ok_or(PullError::NotSet)?;
    let manifest = get_manifest(&base, &token)?;
    if !ota::is_newer(running_version(), running_build(), &manifest) {
        return Ok(Pulled::UpToDate);
    }
    let mut conn = open(&format!("{base}/{}", ota::IMAGE), &token)?;
    let mut esp_ota = EspOta::new().map_err(PullError::Flash)?;
    let mut update = esp_ota.initiate_update().map_err(PullError::Flash)?;
    let mut check = ImageCheck::new(manifest);
    let mut chunk = vec![0u8; 4096];
    let streamed = loop {
        let n = match conn.read(&mut chunk) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(_) => break Err(PullError::Http),
        };
        let part = chunk.get(..n).unwrap_or_default();
        if let Err(e) = check.update(part) {
            break Err(PullError::Check(e));
        }
        if let Err(e) = update.write(part) {
            break Err(PullError::Flash(e));
        }
    };
    // The hash is checked before `complete`, which sets the boot slot. A bad image never boots.
    let checked = streamed.and_then(|()| check.finish().map_err(PullError::Check));
    match checked {
        Ok(()) => {
            update.complete().map_err(PullError::Flash)?;
            Ok(Pulled::Ready(manifest.version))
        }
        Err(e) => {
            if let Err(abort) = update.abort() {
                log::warn!("ota abort: {abort}");
            }
            Err(e)
        }
    }
}
