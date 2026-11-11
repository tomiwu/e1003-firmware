//! Wi-Fi station start (issue 019). Credentials come from NVS namespace `e1003`.
//! Any problem gives an offline [`Outcome`]; the caller goes on with cached data.
//! Issue 136: a button fetch waits for the IP address after a resume.

use std::error::Error;
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi};

use crate::wifi_config::{self, CONNECT_TIMEOUT_S, KEY_PASS, KEY_SSID, NAMESPACE, Outcome};
use crate::wifi_ready::{self, ReadyError, Station, WaitError};

/// The running Wi-Fi driver. Keep it alive while the network is in use.
pub type Wifi = BlockingWifi<EspWifi<'static>>;

/// Starts Wi-Fi and waits up to 15 s for a connection and an IP address.
/// Returns the outcome and, when connected, the driver.
pub fn connect(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
) -> (Outcome, Option<Wifi>) {
    let (name, secret) = match read_credentials(&nvs) {
        Ok(Some(creds)) => creds,
        Ok(None) => return (Outcome::NoCredentials, None),
        Err(_) => return (Outcome::Failed, None),
    };
    if let Err(e) = wifi_config::check(&name, &secret) {
        return (Outcome::BadCredentials(e), None);
    }
    let start = Instant::now();
    let Ok(mut wifi) = start_station(modem, sysloop, nvs, &name, &secret) else {
        return (Outcome::Failed, None);
    };
    match wait_connected(&mut wifi, start) {
        Ok(rssi) => (Outcome::Connected { rssi }, Some(wifi)),
        Err(_) if start.elapsed() >= timeout() => {
            halt(&mut wifi);
            (Outcome::Timeout, None)
        }
        Err(_) => {
            halt(&mut wifi);
            (Outcome::Failed, None)
        }
    }
}

/// Stops the station so modem sleep and PHY teardown do not run during display refresh (issue 105).
pub fn halt(wifi: &mut Wifi) {
    let _ = wifi.disconnect();
    let _ = wifi.stop();
}

/// Ensures the station is up and has an IP before an HTTP GET in the idle loop (issue 136).
/// On failure the station is halted so the next attempt starts clean.
pub fn ready_for_fetch(wifi: &mut Wifi) -> Result<(), ReadyError<EspError>> {
    match wifi_ready::ready_for_fetch(&mut EspStation(wifi), netif_timeout()) {
        Ok(()) => Ok(()),
        Err(e) => {
            halt(wifi);
            Err(e)
        }
    }
}

/// Starts the station again and waits for the IP address, for the OTA check after the boot
/// draw (issue 119). Same wait as [`ready_for_fetch`] (issue 136).
pub fn resume_online(wifi: &mut Wifi) -> Result<(), ReadyError<EspError>> {
    ready_for_fetch(wifi)
}

/// Blocking Wi-Fi as a [`Station`] for [`wifi_ready::ready_for_fetch`].
struct EspStation<'a>(&'a mut Wifi);

impl Station for EspStation<'_> {
    type Error = EspError;

    fn is_started(&self) -> Result<bool, EspError> {
        self.0.is_started()
    }

    fn is_connected(&self) -> Result<bool, EspError> {
        self.0.is_connected()
    }

    fn is_up(&self) -> Result<bool, EspError> {
        self.0.wifi().is_up()
    }

    fn start(&mut self) -> Result<(), EspError> {
        self.0.start()
    }

    fn connect(&mut self) -> Result<(), EspError> {
        self.0.connect()
    }

    fn wait_netif_up(&mut self, timeout: Duration) -> Result<(), WaitError<EspError>> {
        let start = Instant::now();
        match self
            .0
            .ip_wait_while(|| self.0.wifi().is_up().map(|up| !up), Some(timeout))
        {
            Ok(()) => Ok(()),
            Err(e) if start.elapsed() >= timeout => Err(WaitError::Timeout),
            Err(e) => Err(WaitError::Driver(e)),
        }
    }
}

/// Disconnects, stops, and drops the driver (issue 105).
pub fn release(wifi: Option<Wifi>) {
    if let Some(mut w) = wifi {
        halt(&mut w);
    }
}

fn timeout() -> Duration {
    Duration::from_secs(CONNECT_TIMEOUT_S)
}

fn netif_timeout() -> Duration {
    Duration::from_secs(wifi_ready::NETIF_TIMEOUT_S)
}

/// Reads SSID and password. `None` when the namespace or the SSID key is missing.
fn read_credentials(nvs: &EspDefaultNvsPartition) -> Result<Option<(String, String)>, EspError> {
    let Ok(store) = EspNvs::<NvsDefault>::new(nvs.clone(), NAMESPACE, false) else {
        return Ok(None);
    };
    let mut name_buf = [0u8; wifi_config::MAX_SSID + 1];
    let mut secret_buf = [0u8; 64 + 1];
    let Some(name) = store.get_str(KEY_SSID, &mut name_buf)? else {
        return Ok(None);
    };
    let secret = store.get_str(KEY_PASS, &mut secret_buf)?.unwrap_or("");
    Ok(Some((name.to_owned(), secret.to_owned())))
}

fn start_station(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    name: &str,
    secret: &str,
) -> Result<Wifi, Box<dyn Error>> {
    let mut wifi = BlockingWifi::wrap(EspWifi::new(modem, sysloop.clone(), Some(nvs))?, sysloop)?;
    let auth_method = if secret.is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    };
    let (ssid, password) = (
        name.try_into().map_err(|_| "network name too long")?,
        secret.try_into().map_err(|_| "password too long")?,
    );
    let conf = ClientConfiguration {
        ssid,
        password,
        auth_method,
        ..Default::default()
    };
    wifi.set_configuration(&Configuration::Client(conf))?;
    wifi.start()?;
    Ok(wifi)
}

/// Connects and waits for the IP address. Returns the RSSI.
fn wait_connected(wifi: &mut Wifi, start: Instant) -> Result<i8, EspError> {
    wifi.wifi_mut().connect()?;
    let left = || timeout().saturating_sub(start.elapsed());
    wifi.wifi_wait_while(|| wifi.is_connected().map(|c| !c), Some(left()))?;
    wifi.ip_wait_while(|| wifi.wifi().is_up().map(|up| !up), Some(left()))?;
    Ok(wifi.wifi().driver().get_ap_info()?.signal_strength)
}
