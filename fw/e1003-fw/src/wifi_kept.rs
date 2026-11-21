use e1003_core::power::wifi_kept::{
    KeptWifi, StaticIpv4, WIFI_KEPT_BYTES, decode_wifi_kept, encode_wifi_kept, parse_ipv4,
};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::EspError;

use crate::wifi_config::{KEY_WIFI_GW, KEY_WIFI_IP, KEY_WIFI_MASK, NAMESPACE};

const KEPT_NAMESPACE: &str = "kept";
const KEPT_WIFI_KEY: &str = "wifi";
const STATIC_BUF: usize = 16;

/// Loads the kept Wi-Fi blob from NVS.
#[must_use]
pub fn load_kept_wifi(nvs: &EspDefaultNvsPartition) -> Option<KeptWifi> {
    let Ok(store) = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, false) else {
        return None;
    };
    let mut buf = [0u8; WIFI_KEPT_BYTES];
    match store.get_blob(KEPT_WIFI_KEY, &mut buf) {
        Ok(Some(_)) => decode_wifi_kept(&buf),
        _ => None,
    }
}

/// Saves the kept Wi-Fi blob.
///
/// # Errors
/// NVS write error.
pub fn save_kept_wifi(nvs: &EspDefaultNvsPartition, kept: &KeptWifi) -> Result<(), EspError> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), KEPT_NAMESPACE, true)?;
    store.set_blob(KEPT_WIFI_KEY, &encode_wifi_kept(kept))
}

/// Reads optional static IPv4 triple from namespace `e1003`.
#[must_use]
pub fn load_static_ipv4(nvs: &EspDefaultNvsPartition) -> Option<StaticIpv4> {
    let Ok(store) = EspNvs::<NvsDefault>::new(nvs.clone(), NAMESPACE, false) else {
        return None;
    };
    let mut ip_buf = [0u8; STATIC_BUF + 1];
    let mut gw_buf = [0u8; STATIC_BUF + 1];
    let mut mask_buf = [0u8; STATIC_BUF + 1];
    let ip = store
        .get_str(KEY_WIFI_IP, &mut ip_buf)
        .ok()
        .flatten()
        .and_then(parse_ipv4)?;
    let gw = store
        .get_str(KEY_WIFI_GW, &mut gw_buf)
        .ok()
        .flatten()
        .and_then(parse_ipv4)?;
    let mask = store
        .get_str(KEY_WIFI_MASK, &mut mask_buf)
        .ok()
        .flatten()
        .and_then(parse_ipv4)?;
    let stat = StaticIpv4 { ip, gw, mask };
    stat.ok().then_some(stat)
}
