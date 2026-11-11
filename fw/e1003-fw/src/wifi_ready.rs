//! Resume the station and wait for an IP before a button fetch (issue 136).
//! Pure std code, so the host can test it with `rustc --test`.

use std::fmt;
use std::time::Duration;

/// Longest wait for the IP address after a resume, in seconds.
pub const NETIF_TIMEOUT_S: u64 = 15;

/// Station control used by [`ready_for_fetch`].
pub trait Station {
    /// Driver error type.
    type Error;
    /// True when the driver has started the station.
    fn is_started(&self) -> Result<bool, Self::Error>;
    /// True when the station is associated with an access point.
    fn is_connected(&self) -> Result<bool, Self::Error>;
    /// True when the interface has an IP address.
    fn is_up(&self) -> Result<bool, Self::Error>;
    /// Starts the station.
    fn start(&mut self) -> Result<(), Self::Error>;
    /// Connects the station to the configured access point.
    fn connect(&mut self) -> Result<(), Self::Error>;
    /// Waits until the interface has an IP address, or fails when `timeout` elapses.
    fn wait_netif_up(&mut self, timeout: Duration) -> Result<(), ReadyError<Self::Error>>;
}

/// Failure of [`ready_for_fetch`] or [`Station::wait_netif_up`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyError<E> {
    /// No IP address within the wait.
    Timeout,
    /// The driver returned an error.
    Driver(E),
}

impl<E: fmt::Display> fmt::Display for ReadyError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadyError::Timeout => {
                write!(f, "wifi offline: no connection in {NETIF_TIMEOUT_S} s")
            }
            ReadyError::Driver(e) => write!(f, "wifi: {e}"),
        }
    }
}

/// True when the station is started, associated, and has an IP address.
#[must_use]
pub fn online<S: Station>(wifi: &S) -> bool {
    matches!(wifi.is_started(), Ok(true))
        && matches!(wifi.is_connected(), Ok(true))
        && matches!(wifi.is_up(), Ok(true))
}

/// Ensures the station is up before an HTTP GET. When the station is not online, starts it,
/// connects it, and waits for an IP address up to `timeout`.
///
/// # Errors
/// [`ReadyError::Timeout`] when the IP wait ends with no address; [`ReadyError::Driver`] when
/// start, connect or the wait fails in the driver.
pub fn ready_for_fetch<S: Station>(
    wifi: &mut S,
    timeout: Duration,
) -> Result<(), ReadyError<S::Error>> {
    if online(wifi) {
        return Ok(());
    }
    wifi.start().map_err(ReadyError::Driver)?;
    wifi.connect().map_err(ReadyError::Driver)?;
    wifi.wait_netif_up(timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        started: bool,
        connected: bool,
        up: bool,
        /// When set, `wait_netif_up` succeeds and sets `up`.
        up_on_wait: bool,
        /// When set, `start` fails with this error.
        start_err: Option<&'static str>,
        /// When set, `connect` fails with this error.
        connect_err: Option<&'static str>,
        /// When set, `wait_netif_up` returns a driver error.
        wait_err: Option<&'static str>,
        calls: Vec<&'static str>,
        seen_timeout: Option<Duration>,
    }

    impl Station for Fake {
        type Error = &'static str;

        fn is_started(&self) -> Result<bool, Self::Error> {
            Ok(self.started)
        }

        fn is_connected(&self) -> Result<bool, Self::Error> {
            Ok(self.connected)
        }

        fn is_up(&self) -> Result<bool, Self::Error> {
            Ok(self.up)
        }

        fn start(&mut self) -> Result<(), Self::Error> {
            self.calls.push("start");
            if let Some(e) = self.start_err {
                return Err(e);
            }
            self.started = true;
            Ok(())
        }

        fn connect(&mut self) -> Result<(), Self::Error> {
            self.calls.push("connect");
            if let Some(e) = self.connect_err {
                return Err(e);
            }
            self.connected = true;
            Ok(())
        }

        fn wait_netif_up(&mut self, timeout: Duration) -> Result<(), ReadyError<Self::Error>> {
            self.calls.push("wait_netif_up");
            self.seen_timeout = Some(timeout);
            if let Some(e) = self.wait_err {
                return Err(ReadyError::Driver(e));
            }
            if self.up_on_wait {
                self.up = true;
                Ok(())
            } else {
                Err(ReadyError::Timeout)
            }
        }
    }

    fn timeout() -> Duration {
        Duration::from_secs(NETIF_TIMEOUT_S)
    }

    #[test]
    fn resume_then_netif_up() {
        let mut wifi = Fake {
            up_on_wait: true,
            ..Fake::default()
        };
        assert_eq!(ready_for_fetch(&mut wifi, timeout()), Ok(()));
        assert_eq!(wifi.calls, ["start", "connect", "wait_netif_up"]);
        assert_eq!(wifi.seen_timeout, Some(timeout()));
        assert!(online(&wifi));
    }

    #[test]
    fn resume_then_timeout() {
        let mut wifi = Fake::default();
        assert_eq!(
            ready_for_fetch(&mut wifi, timeout()),
            Err(ReadyError::Timeout)
        );
        assert_eq!(wifi.calls, ["start", "connect", "wait_netif_up"]);
        assert_eq!(wifi.seen_timeout, Some(timeout()));
        assert!(!wifi.up);
        assert_eq!(
            ReadyError::<&str>::Timeout.to_string(),
            "wifi offline: no connection in 15 s"
        );
    }

    #[test]
    fn already_online_skips_resume() {
        let mut wifi = Fake {
            started: true,
            connected: true,
            up: true,
            ..Fake::default()
        };
        assert_eq!(ready_for_fetch(&mut wifi, timeout()), Ok(()));
        assert!(wifi.calls.is_empty());
    }

    #[test]
    fn start_driver_error() {
        let mut wifi = Fake {
            start_err: Some("start failed"),
            ..Fake::default()
        };
        assert_eq!(
            ready_for_fetch(&mut wifi, timeout()),
            Err(ReadyError::Driver("start failed"))
        );
        assert_eq!(wifi.calls, ["start"]);
        assert_eq!(
            ReadyError::Driver("start failed").to_string(),
            "wifi: start failed"
        );
    }

    #[test]
    fn connect_driver_error() {
        let mut wifi = Fake {
            connect_err: Some("connect failed"),
            ..Fake::default()
        };
        assert_eq!(
            ready_for_fetch(&mut wifi, timeout()),
            Err(ReadyError::Driver("connect failed"))
        );
        assert_eq!(wifi.calls, ["start", "connect"]);
    }

    #[test]
    fn wait_driver_error() {
        let mut wifi = Fake {
            wait_err: Some("wait failed"),
            ..Fake::default()
        };
        assert_eq!(
            ready_for_fetch(&mut wifi, timeout()),
            Err(ReadyError::Driver("wait failed"))
        );
        assert_eq!(wifi.calls, ["start", "connect", "wait_netif_up"]);
    }
}
