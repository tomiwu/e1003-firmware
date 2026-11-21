use std::fmt;

/// NVS namespace of the device settings.
pub const NAMESPACE: &str = "e1003";
/// NVS key of the Wi-Fi network name.
pub const KEY_SSID: &str = "wifi_ssid";
/// NVS key of the Wi-Fi password (empty for an open network).
pub const KEY_PASS: &str = "wifi_pass";
/// Optional dotted-decimal static STA address (never logged, issue 292).
pub const KEY_WIFI_IP: &str = "wifi_ip";
/// Optional static gateway (`KEY_WIFI_IP` must be set too).
pub const KEY_WIFI_GW: &str = "wifi_gw";
/// Optional static netmask (`KEY_WIFI_IP` must be set too).
pub const KEY_WIFI_MASK: &str = "wifi_mask";
/// NVS key of the data server base URL, e.g. `http://<home-server>:<port>` (issue 021).
pub const KEY_SERVER_URL: &str = "server_url";
/// Longest server URL, in bytes.
pub const MAX_SERVER_URL: usize = 128;
/// Longest wait for one data GET, in seconds.
pub const HTTP_TIMEOUT_S: u64 = 10;
/// Flash partition of the data cache (`data, nvs`; see ADR 0007 and issue 025).
pub const CACHE_PARTITION: &str = "storage";
/// NVS namespace of the cache entry in [`CACHE_PARTITION`].
pub const CACHE_NAMESPACE: &str = "cache";
/// NVS key of the cache entry.
pub const CACHE_KEY: &str = "data";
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

/// True when `url` can be a server base URL: `http://`, a host, at most [`MAX_SERVER_URL`]
/// bytes, no spaces. HTTPS is not used (data contract: plain HTTP in the home network).
#[must_use]
pub fn server_url_ok(url: &str) -> bool {
    url.len() <= MAX_SERVER_URL
        && url
            .strip_prefix("http://")
            .is_some_and(|host| !host.is_empty() && !host.starts_with('/'))
        && !url.contains(char::is_whitespace)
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
    fn server_url_rules() {
        assert!(server_url_ok("http://test.invalid:8080"));
        assert!(server_url_ok("http://192.0.2.1/"));
        assert!(!server_url_ok("https://test.invalid"));
        assert!(!server_url_ok("http://"));
        assert!(!server_url_ok("http:///x"));
        assert!(!server_url_ok("http://a b"));
        assert!(!server_url_ok(&format!(
            "http://{}",
            "h".repeat(MAX_SERVER_URL)
        )));
    }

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
