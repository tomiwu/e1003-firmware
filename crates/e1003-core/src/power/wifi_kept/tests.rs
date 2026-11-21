use proptest::prelude::*;

use super::*;

const AP_MAC: [u8; 6] = [0x02, 0x11, 0x22, 0x33, 0x44, 0x55];
const CH: u8 = 6;
const IP: Ipv4 = Ipv4([192, 0, 2, 10]);
const GW: Ipv4 = Ipv4([192, 0, 2, 1]);
const MASK: Ipv4 = Ipv4([255, 255, 255, 0]);

fn sample_lease() -> WifiLease {
    WifiLease {
        ip: IP,
        gw: GW,
        mask: MASK,
    }
}

fn sample_kept() -> KeptWifi {
    KeptWifi {
        channel: CH,
        ap_mac: AP_MAC,
        lease: Some(sample_lease()),
    }
}

#[test]
fn parse_ipv4_accepts_rfc5737_and_rejects_garbage() {
    assert_eq!(parse_ipv4("192.0.2.10"), Some(IP));
    assert_eq!(parse_ipv4("256.0.0.1"), None);
    assert_eq!(parse_ipv4("1.2.3"), None);
    assert_eq!(parse_ipv4("1.2.3.4.5"), None);
    assert_eq!(parse_ipv4(""), None);
}

#[test]
fn encode_decode_round_trip_with_and_without_lease() {
    let with = sample_kept();
    assert_eq!(decode_wifi_kept(&encode_wifi_kept(&with)), Some(with));
    let bare = KeptWifi {
        channel: 11,
        ap_mac: [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff],
        lease: None,
    };
    assert_eq!(decode_wifi_kept(&encode_wifi_kept(&bare)), Some(bare));
}

#[test]
fn decode_rejects_bad_magic_channel_and_ap_mac() {
    let mut bytes = encode_wifi_kept(&sample_kept());
    bytes[0] = 0;
    assert_eq!(decode_wifi_kept(&bytes), None);
    bytes[0] = WIFI_KEPT_MAGIC;
    bytes[2] = 0;
    assert_eq!(decode_wifi_kept(&bytes), None);
    bytes[2] = CH;
    bytes[4..10].fill(0);
    assert_eq!(decode_wifi_kept(&bytes), None);
}

#[test]
fn connect_plan_fast_on_ask_with_valid_kept() {
    let kept = sample_kept();
    let plan = connect_plan(&PlanInput {
        ask_wake: true,
        kept: Some(kept),
        static_ip: None,
    });
    assert_eq!(
        plan,
        WifiConnectPlan::Fast {
            kept,
            ip: IpSource::Lease(sample_lease()),
        }
    );
}

#[test]
fn connect_plan_scan_when_not_ask_or_kept_invalid() {
    let kept = sample_kept();
    assert_eq!(
        connect_plan(&PlanInput {
            ask_wake: false,
            kept: Some(kept),
            static_ip: None,
        }),
        WifiConnectPlan::Scan
    );
    assert_eq!(
        connect_plan(&PlanInput {
            ask_wake: true,
            kept: None,
            static_ip: None,
        }),
        WifiConnectPlan::Scan
    );
}

#[test]
fn connect_plan_static_overrides_lease() {
    let kept = sample_kept();
    let stat = StaticIpv4 {
        ip: Ipv4([192, 0, 2, 20]),
        gw: GW,
        mask: MASK,
    };
    assert_eq!(
        connect_plan(&PlanInput {
            ask_wake: true,
            kept: Some(kept),
            static_ip: Some(stat),
        }),
        WifiConnectPlan::Fast {
            kept,
            ip: IpSource::Static(stat),
        }
    );
}

#[test]
fn fallback_plan_only_after_fast() {
    let kept = sample_kept();
    let fast = WifiConnectPlan::Fast {
        kept,
        ip: IpSource::Dhcp,
    };
    assert_eq!(fallback_plan(fast), WifiConnectPlan::Scan);
    assert_eq!(fallback_plan(WifiConnectPlan::Scan), WifiConnectPlan::Scan);
}

proptest! {
    #[test]
    fn kept_round_trip_without_lease(ch in 1u8..=14u8, b0 in 1u8..=255u8) {
        let kept = KeptWifi {
            channel: ch,
            ap_mac: [b0, 0x11, 0x22, 0x33, 0x44, 0x55],
            lease: None,
        };
        prop_assert_eq!(decode_wifi_kept(&encode_wifi_kept(&kept)), Some(kept));
    }
}
