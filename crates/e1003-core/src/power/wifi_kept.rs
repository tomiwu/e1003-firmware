//! Kept Wi-Fi association for fast reconnect on ask wakes (VA-D23 / issue 292).

#[cfg(test)]
mod tests;

/// IPv4 address as four octets. No parsing of host-specific values in production logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ipv4(pub [u8; 4]);

/// Last DHCP lease or fixed addresses used on the STA interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WifiLease {
    pub ip: Ipv4,
    pub gw: Ipv4,
    pub mask: Ipv4,
}

/// Optional static IPv4 from NVS keys (`wifi_ip`, `wifi_gw`, `wifi_mask`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticIpv4 {
    pub ip: Ipv4,
    pub gw: Ipv4,
    pub mask: Ipv4,
}

/// Channel, access-point link address, and an optional last lease saved after a successful connect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptWifi {
    pub channel: u8,
    pub ap_mac: [u8; 6],
    pub lease: Option<WifiLease>,
}

/// How to obtain an IP address on a fast ask reconnect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpSource {
    /// Normal DHCP after association.
    Dhcp,
    /// `e1003` NVS static keys override the kept lease.
    Static(StaticIpv4),
    /// Reuse the last lease from the kept blob when no static NVS triple is set.
    Lease(WifiLease),
}

/// Normal full-channel scan or fast reconnect using kept state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiConnectPlan {
    Scan,
    Fast { kept: KeptWifi, ip: IpSource },
}

/// Inputs of [`connect_plan`].
#[derive(Debug, Clone, Copy)]
pub struct PlanInput {
    pub ask_wake: bool,
    pub kept: Option<KeptWifi>,
    pub static_ip: Option<StaticIpv4>,
}

/// Longest wait for the fast path before falling back to a full scan, in seconds (VA-D23).
pub const FAST_CONNECT_TIMEOUT_S: u64 = 5;

pub const WIFI_KEPT_BYTES: usize = 24;
const WIFI_KEPT_MAGIC: u8 = 0xE2;
const WIFI_KEPT_VERSION: u8 = 1;
const FLAG_LEASE: u8 = 1;

/// Parses dotted decimal IPv4. Rejects empty strings and out-of-range octets.
#[must_use]
pub fn parse_ipv4(s: &str) -> Option<Ipv4> {
    let mut octets = [0u8; 4];
    let mut count = 0usize;
    for part in s.split('.') {
        if count >= 4 || part.is_empty() {
            return None;
        }
        let Ok(v) = part.parse::<u16>() else {
            return None;
        };
        let v = u8::try_from(v).ok()?;
        let slot = octets.get_mut(count)?;
        *slot = v;
        count += 1;
    }
    (count == 4).then_some(Ipv4(octets))
}

/// True when `channel` and the link address are usable for fast reconnect.
#[must_use]
pub const fn kept_wifi_ok(c: u8, ap_mac: &[u8; 6]) -> bool {
    c >= 1 && c <= 14 && !ap_mac_is_zero(*ap_mac)
}

#[must_use]
const fn ap_mac_is_zero(ap_mac: [u8; 6]) -> bool {
    ap_mac[0] == 0
        && ap_mac[1] == 0
        && ap_mac[2] == 0
        && ap_mac[3] == 0
        && ap_mac[4] == 0
        && ap_mac[5] == 0
}

impl KeptWifi {
    /// True when this record can be used for fast reconnect.
    #[must_use]
    pub const fn ok(&self) -> bool {
        kept_wifi_ok(self.channel, &self.ap_mac)
    }
}

impl WifiLease {
    /// True when every field is a non-zero address and the mask is a prefix mask.
    #[must_use]
    pub fn ok(&self) -> bool {
        ipv4_nonzero(self.ip) && ipv4_nonzero(self.gw) && mask_ok(self.mask)
    }
}

impl StaticIpv4 {
    /// Same rules as [`WifiLease::ok`].
    #[must_use]
    pub fn ok(&self) -> bool {
        WifiLease {
            ip: self.ip,
            gw: self.gw,
            mask: self.mask,
        }
        .ok()
    }
}

/// Chooses fast reconnect on an ask wake when kept state is valid. Static NVS overrides lease.
#[must_use]
pub fn connect_plan(input: &PlanInput) -> WifiConnectPlan {
    if !input.ask_wake {
        return WifiConnectPlan::Scan;
    }
    let Some(kept) = input.kept.filter(KeptWifi::ok) else {
        return WifiConnectPlan::Scan;
    };
    let ip = input.static_ip.filter(StaticIpv4::ok).map_or_else(
        || {
            kept.lease
                .filter(WifiLease::ok)
                .map_or(IpSource::Dhcp, IpSource::Lease)
        },
        IpSource::Static,
    );
    WifiConnectPlan::Fast { kept, ip }
}

/// After a failed fast attempt the firmware runs a normal scan.
#[must_use]
pub const fn fallback_plan(failed: WifiConnectPlan) -> WifiConnectPlan {
    match failed {
        WifiConnectPlan::Fast { .. } => WifiConnectPlan::Scan,
        other @ WifiConnectPlan::Scan => other,
    }
}

/// Encodes kept Wi-Fi state for NVS namespace `kept`, key `wifi`.
#[must_use]
pub fn encode_wifi_kept(k: &KeptWifi) -> [u8; WIFI_KEPT_BYTES] {
    let mut out = [0u8; WIFI_KEPT_BYTES];
    let flags = u8::from(k.lease.as_ref().is_some_and(WifiLease::ok)) & FLAG_LEASE;
    let head = [WIFI_KEPT_MAGIC, WIFI_KEPT_VERSION, k.channel, flags];
    out[..4].copy_from_slice(&head);
    out[4..10].copy_from_slice(&k.ap_mac);
    if let Some(lease) = k.lease.as_ref().filter(|l| WifiLease::ok(l)) {
        out[10..14].copy_from_slice(&lease.ip.0);
        out[14..18].copy_from_slice(&lease.gw.0);
        out[18..22].copy_from_slice(&lease.mask.0);
    }
    out
}

/// Decodes bytes from NVS. Bad or unknown bytes give `None`.
#[must_use]
pub fn decode_wifi_kept(bytes: &[u8]) -> Option<KeptWifi> {
    let buf: &[u8; WIFI_KEPT_BYTES] = bytes.try_into().ok()?;
    let [magic, version, channel, flags, ref rest @ ..] = *buf;
    if magic != WIFI_KEPT_MAGIC || version != WIFI_KEPT_VERSION {
        return None;
    }
    let ap_mac: [u8; 6] = rest[..6].try_into().ok()?;
    if !kept_wifi_ok(channel, &ap_mac) {
        return None;
    }
    let lease = (flags & FLAG_LEASE != 0).then_some(WifiLease {
        ip: Ipv4(quad(&buf[10..14])?),
        gw: Ipv4(quad(&buf[14..18])?),
        mask: Ipv4(quad(&buf[18..22])?),
    });
    if lease.is_some_and(|l| !l.ok()) {
        return None;
    }
    Some(KeptWifi {
        channel,
        ap_mac,
        lease,
    })
}

fn quad(slice: &[u8]) -> Option<[u8; 4]> {
    <[u8; 4]>::try_from(slice).ok()
}

fn ipv4_nonzero(ip: Ipv4) -> bool {
    ip.0 != [0, 0, 0, 0]
}

fn mask_ok(Ipv4(mask): Ipv4) -> bool {
    let bits = u32::from_be_bytes(mask);
    if bits == 0 {
        return false;
    }
    let inv = !bits;
    inv & (inv + 1) == 0
}
