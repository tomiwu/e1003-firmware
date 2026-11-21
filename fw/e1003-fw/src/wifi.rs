use std::error::Error;
use std::time::{Duration, Instant};

use e1003_core::power::wifi_kept::{
    FAST_CONNECT_TIMEOUT_S, IpSource, Ipv4, KeptWifi, PlanInput, WifiConnectPlan, WifiLease,
    connect_plan,
};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{
    AccessPointInfo, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
    ScanMethod,
};

use crate::wifi_config::{self, CONNECT_TIMEOUT_S, KEY_PASS, KEY_SSID, NAMESPACE, Outcome};
use crate::wifi_kept::{load_kept_wifi, load_static_ipv4, save_kept_wifi};
use crate::wifi_ready::{self, ReadyError, Station};

/// The running Wi-Fi driver. Keep it alive while the network is in use.
pub type Wifi = BlockingWifi<EspWifi<'static>>;

/// Starts Wi-Fi and waits up to 15 s for a connection and an IP address.
/// Returns the outcome and, when connected, the driver.
pub fn connect(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
) -> (Outcome, Option<Wifi>) {
    attempt_connect(modem, sysloop, nvs, WifiConnectPlan::Scan)
}

/// Wi-Fi for an ask wake: fast reconnect with kept channel and AP link address, then full scan on failure.
pub fn connect_ask(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
) -> (Outcome, Option<Wifi>) {
    let plan = connect_plan(&PlanInput {
        ask_wake: true,
        kept: load_kept_wifi(&nvs),
        static_ip: load_static_ipv4(&nvs),
    });
    match plan {
        WifiConnectPlan::Fast { .. } => log::info!("wifi ask: fast reconnect"),
        WifiConnectPlan::Scan => log::info!("wifi ask: full scan"),
    }
    let (name, secret) = match read_credentials(&nvs) {
        Ok(Some(creds)) => creds,
        Ok(None) => return (Outcome::NoCredentials, None),
        Err(_) => return (Outcome::Failed, None),
    };
    if let Err(e) = wifi_config::check(&name, &secret) {
        return (Outcome::BadCredentials(e), None);
    }
    let Ok(mut wifi) = start_station(modem, sysloop, nvs.clone(), &name, &secret, plan) else {
        return (Outcome::Failed, None);
    };
    let fast = matches!(plan, WifiConnectPlan::Fast { .. });
    let wait_s = if fast {
        FAST_CONNECT_TIMEOUT_S
    } else {
        CONNECT_TIMEOUT_S
    };
    let start = Instant::now();
    let ip = ip_source(plan);
    match wait_connected(&mut wifi, start, wait_s, ip) {
        Ok(rssi) => finish_connected(&nvs, rssi, wifi),
        Err(_) if !fast => fail_offline(&mut wifi, start, wait_s),
        Err(_) => {
            log::info!("wifi ask: fast fallback");
            match fallback_scan(&mut wifi, &name, &secret) {
                Ok(rssi) => finish_connected(&nvs, rssi, wifi),
                Err(_) => fail_offline(&mut wifi, start, CONNECT_TIMEOUT_S),
            }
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
    wifi_ready::ready_for_fetch(&mut EspStation(wifi), netif_timeout()).inspect_err(|_| {
        halt(wifi);
    })
}

/// Starts the station again and waits for the IP address, for the OTA check after the boot
/// draw (issue 119). Same wait as [`ready_for_fetch`] (issue 136).
pub fn resume_online(wifi: &mut Wifi) -> Result<(), ReadyError<EspError>> {
    ready_for_fetch(wifi)
}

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

    fn wait_netif_up(&mut self, timeout: Duration) -> Result<(), ReadyError<EspError>> {
        let start = Instant::now();
        match self
            .0
            .ip_wait_while(|| self.0.wifi().is_up().map(|up| !up), Some(timeout))
        {
            Ok(()) => Ok(()),
            Err(_) if start.elapsed() >= timeout => Err(ReadyError::Timeout),
            Err(e) => Err(ReadyError::Driver(e)),
        }
    }
}

/// Disconnects, stops, and drops the driver (issue 105).
pub fn release(wifi: Option<Wifi>) {
    if let Some(mut w) = wifi {
        halt(&mut w);
    }
}

fn attempt_connect(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    plan: WifiConnectPlan,
) -> (Outcome, Option<Wifi>) {
    let (name, secret) = match read_credentials(&nvs) {
        Ok(Some(creds)) => creds,
        Ok(None) => return (Outcome::NoCredentials, None),
        Err(_) => return (Outcome::Failed, None),
    };
    if let Err(e) = wifi_config::check(&name, &secret) {
        return (Outcome::BadCredentials(e), None);
    }
    let wait_s = connect_timeout(plan);
    let start = Instant::now();
    let Ok(mut wifi) = start_station(modem, sysloop, nvs.clone(), &name, &secret, plan) else {
        return (Outcome::Failed, None);
    };
    let ip = ip_source(plan);
    match wait_connected(&mut wifi, start, wait_s, ip) {
        Ok(rssi) => finish_connected(&nvs, rssi, wifi),
        Err(_) => fail_offline(&mut wifi, start, wait_s),
    }
}

fn connect_timeout(plan: WifiConnectPlan) -> u64 {
    match plan {
        WifiConnectPlan::Fast { .. } => FAST_CONNECT_TIMEOUT_S,
        WifiConnectPlan::Scan => CONNECT_TIMEOUT_S,
    }
}

fn ip_source(plan: WifiConnectPlan) -> IpSource {
    match plan {
        WifiConnectPlan::Fast { ip, .. } => ip,
        WifiConnectPlan::Scan => IpSource::Dhcp,
    }
}

fn timeout_secs(wait_s: u64) -> Duration {
    Duration::from_secs(wait_s)
}

fn netif_timeout() -> Duration {
    Duration::from_secs(wifi_ready::NETIF_TIMEOUT_S)
}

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
    plan: WifiConnectPlan,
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
    let (channel, ap_mac, scan_method) = match plan {
        WifiConnectPlan::Fast { kept, .. } => {
            (Some(kept.channel), Some(kept.ap_mac), ScanMethod::FastScan)
        }
        WifiConnectPlan::Scan => (None, None, ScanMethod::default()),
    };
    let conf = ClientConfiguration {
        ssid,
        password,
        auth_method,
        channel,
        scan_method,
        ..Default::default()
    };
    wifi.set_configuration(&Configuration::Client(conf))?;
    if let Some(mac) = ap_mac {
        pin_ap_link(&mut wifi, mac)?;
    }
    wifi.start()?;
    Ok(wifi)
}

#[allow(unsafe_code)]
fn pin_ap_link(_wifi: &mut Wifi, mac: [u8; 6]) -> Result<(), EspError> {
    use core::mem::offset_of;
    use esp_idf_svc::sys::{
        esp_wifi_get_config, esp_wifi_set_config, wifi_config_t, wifi_interface_t_WIFI_IF_STA,
        wifi_sta_config_t,
    };
    let mut raw = wifi_config_t::default();
    unsafe {
        EspError::convert(esp_wifi_get_config(wifi_interface_t_WIFI_IF_STA, &mut raw))?;
        let sta = &mut raw.sta;
        let base = sta as *mut wifi_sta_config_t as *mut u8;
        let mac_off = offset_of!(wifi_sta_config_t, bssid);
        core::ptr::copy_nonoverlapping(mac.as_ptr(), base.add(mac_off), 6);
        let flag_off = offset_of!(wifi_sta_config_t, bssid_set);
        base.add(flag_off).write(1);
        EspError::convert(esp_wifi_set_config(wifi_interface_t_WIFI_IF_STA, &mut raw))?;
    }
    Ok(())
}

#[allow(unsafe_code)]
fn ap_link_addr(ap: &AccessPointInfo) -> [u8; 6] {
    use core::mem::offset_of;
    let base = ap as *const AccessPointInfo as *const u8;
    let off = offset_of!(AccessPointInfo, bssid);
    unsafe { *base.add(off).cast::<[u8; 6]>() }
}

fn wait_connected(
    wifi: &mut Wifi,
    start: Instant,
    wait_s: u64,
    ip: IpSource,
) -> Result<i8, EspError> {
    let budget = || timeout_secs(wait_s).saturating_sub(start.elapsed());
    wifi.wifi_mut().connect()?;
    wifi.wifi_wait_while(|| wifi.is_connected().map(|c| !c), Some(budget()))?;
    apply_ip(wifi, ip)?;
    wifi.ip_wait_while(|| wifi.wifi().is_up().map(|up| !up), Some(budget()))?;
    Ok(wifi.wifi().driver().get_ap_info()?.signal_strength)
}

#[allow(unsafe_code)]
fn apply_ip(wifi: &mut Wifi, ip: IpSource) -> Result<(), EspError> {
    let lease = match ip {
        IpSource::Dhcp => return Ok(()),
        IpSource::Static(s) => WifiLease {
            ip: s.ip,
            gw: s.gw,
            mask: s.mask,
        },
        IpSource::Lease(l) => l,
    };
    let netif = wifi.wifi().sta_netif().handle();
    let ip_oct = lease.ip.0;
    let gw_oct = lease.gw.0;
    let mask_oct = lease.mask.0;
    unsafe {
        use esp_idf_svc::sys::{
            esp_ip4_addr_t, esp_netif_dhcpc_stop, esp_netif_ip_info_t, esp_netif_set_ip_info,
        };
        EspError::convert(esp_netif_dhcpc_stop(netif))?;
        let info = esp_netif_ip_info_t {
            ip: esp_ip4_addr_t {
                addr: u32::from_be_bytes(ip_oct),
            },
            gw: esp_ip4_addr_t {
                addr: u32::from_be_bytes(gw_oct),
            },
            netmask: esp_ip4_addr_t {
                addr: u32::from_be_bytes(mask_oct),
            },
        };
        EspError::convert(esp_netif_set_ip_info(netif, &info as *const _))?;
    }
    Ok(())
}

fn kept_from_wifi(wifi: &Wifi) -> Option<KeptWifi> {
    let ap: AccessPointInfo = wifi.wifi().driver().get_ap_info().ok()?;
    let ip = wifi.wifi().sta_netif().get_ip_info().ok()?;
    let lease = WifiLease {
        ip: Ipv4(ip.ip.octets()),
        gw: Ipv4(ip.subnet.gateway.octets()),
        mask: prefix_mask_ipv4(ip.subnet.mask.0),
    };
    if !lease.ok() {
        return None;
    }
    let kept = KeptWifi {
        channel: ap.channel,
        ap_mac: ap_link_addr(&ap),
        lease: Some(lease),
    };
    kept.ok().then_some(kept)
}

fn prefix_mask_ipv4(bits: u8) -> Ipv4 {
    let addr: u32 = ((1u32 << (32 - u32::from(bits))) - 1) ^ 0xffff_ffff;
    Ipv4(addr.to_be_bytes())
}

fn finish_connected(nvs: &EspDefaultNvsPartition, rssi: i8, wifi: Wifi) -> (Outcome, Option<Wifi>) {
    if let Some(kept) = kept_from_wifi(&wifi) {
        let _ = save_kept_wifi(nvs, &kept);
    }
    (Outcome::Connected { rssi }, Some(wifi))
}

fn fail_offline(wifi: &mut Wifi, start: Instant, wait_s: u64) -> (Outcome, Option<Wifi>) {
    let outcome = if start.elapsed() >= Duration::from_secs(wait_s) {
        Outcome::Timeout
    } else {
        Outcome::Failed
    };
    halt(wifi);
    (outcome, None)
}

fn fallback_scan(wifi: &mut Wifi, name: &str, secret: &str) -> Result<i8, ()> {
    let _ = wifi.disconnect();
    let auth_method = if secret.is_empty() {
        AuthMethod::None
    } else {
        AuthMethod::WPA2Personal
    };
    let (ssid, password) = (
        name.try_into().map_err(|_| ())?,
        secret.try_into().map_err(|_| ())?,
    );
    let conf = ClientConfiguration {
        ssid,
        password,
        auth_method,
        ..Default::default()
    };
    wifi.set_configuration(&Configuration::Client(conf))
        .map_err(|_| ())?;
    let start = Instant::now();
    wait_connected(wifi, start, CONNECT_TIMEOUT_S, IpSource::Dhcp).map_err(|_| ())
}
