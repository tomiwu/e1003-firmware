//! Wi-Fi settings and outcomes. Pure std code, so the host can test it with `rustc --test`.
//! The SSID and the password never go into a log line.

use std::fmt;

/// NVS namespace of the device settings.
pub const NAMESPACE: &str = "e1003";
/// NVS key of the Wi-Fi network name.
pub const KEY_SSID: &str = "wifi_ssid";
/// NVS key of the Wi-Fi password (empty for an open network).
pub const KEY_PASS: &str = "wifi_pass";
/// Longest wait for the connection and the IP address, in seconds. Then offline mode.
pub const CONNECT_TIMEOUT_S: u64 = 15;
/// Longest SSID in bytes (802.11).
pub const MAX_SSID: usize = 32;
/// Shortest and longest WPA2 passphrase in bytes.
pub const PASS_LEN: std::ops::RangeInclusive<usize> = 8..=63;

/// Why stored credentials cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredError {
    /// The SSID is empty.
    EmptySsid,
    /// The SSID is longer than 32 bytes.
    LongSsid,
    /// The password is not empty and not 8 to 63 bytes.
    PassLength,
}

/// Checks the credentials. An empty password means an open network.
///
/// # Errors
/// The first problem found.
pub fn check(name: &str, secret: &str) -> Result<(), CredError> {
    if name.is_empty() {
        return Err(CredError::EmptySsid);
    }
    if name.len() > MAX_SSID {
        return Err(CredError::LongSsid);
    }
    if !secret.is_empty() && !PASS_LEN.contains(&secret.len()) {
        return Err(CredError::PassLength);
    }
    Ok(())
}

/// The result of the Wi-Fi start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Connected and has an IP address.
    Connected {
        /// Signal strength of the access point in dBm.
        rssi: i8,
    },
    /// No credentials in NVS.
    NoCredentials,
    /// The stored credentials are not valid.
    BadCredentials(CredError),
    /// No connection within [`CONNECT_TIMEOUT_S`].
    Timeout,
    /// The Wi-Fi driver gave an error.
    Failed,
}

impl Outcome {
    /// True when the device runs in offline mode (shows the cached data and the offline icon).
    #[must_use]
    pub fn offline(self) -> bool {
        !matches!(self, Outcome::Connected { .. })
    }

    /// The RSSI when connected.
    #[must_use]
    pub fn rssi(self) -> Option<i8> {
        match self {
            Outcome::Connected { rssi } => Some(rssi),
            _ => None,
        }
    }
}

/// Log text of the outcome. It has no SSID and no password.
impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Connected { rssi } => write!(f, "wifi connected, rssi {rssi} dBm"),
            Outcome::NoCredentials => write!(f, "wifi offline: no credentials in nvs"),
            Outcome::BadCredentials(e) => write!(f, "wifi offline: bad credentials ({e:?})"),
            Outcome::Timeout => write!(f, "wifi offline: no connection in {CONNECT_TIMEOUT_S} s"),
            Outcome::Failed => write!(f, "wifi offline: driver error"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_rules() {
        assert_eq!(check("net", "12345678"), Ok(()));
        assert_eq!(check("net", ""), Ok(()), "open network");
        assert_eq!(check("", "12345678"), Err(CredError::EmptySsid));
        assert_eq!(check(&"s".repeat(33), ""), Err(CredError::LongSsid));
        assert_eq!(check(&"s".repeat(32), ""), Ok(()));
        assert_eq!(check("net", "1234567"), Err(CredError::PassLength));
        assert_eq!(check("net", &"p".repeat(63)), Ok(()));
        assert_eq!(check("net", &"p".repeat(64)), Err(CredError::PassLength));
    }

    #[test]
    fn only_connected_is_online() {
        assert!(!Outcome::Connected { rssi: -60 }.offline());
        for o in [
            Outcome::NoCredentials,
            Outcome::BadCredentials(CredError::EmptySsid),
            Outcome::Timeout,
            Outcome::Failed,
        ] {
            assert!(o.offline(), "{o:?}");
            assert_eq!(o.rssi(), None);
        }
        assert_eq!(Outcome::Connected { rssi: -60 }.rssi(), Some(-60));
    }

    #[test]
    fn log_text_has_no_secrets() {
        let text = Outcome::BadCredentials(CredError::PassLength).to_string();
        assert_eq!(text, "wifi offline: bad credentials (PassLength)");
        assert_eq!(
            Outcome::Timeout.to_string(),
            "wifi offline: no connection in 15 s"
        );
        assert_eq!(
            Outcome::Connected { rssi: -61 }.to_string(),
            "wifi connected, rssi -61 dBm"
        );
    }
}
