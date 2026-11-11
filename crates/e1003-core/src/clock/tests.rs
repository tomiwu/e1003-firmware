use proptest::prelude::*;

use super::*;

fn dt(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> DateTime {
    DateTime {
        date: Date { year, month, day },
        time: Time { hour, minute },
        second,
    }
}

#[test]
fn bcd_round_trip_and_bad_digits() {
    assert_eq!(from_bcd(0x59), Some(59));
    assert_eq!(from_bcd(0x00), Some(0));
    assert_eq!(from_bcd(0x5A), None);
    assert_eq!(from_bcd(0xA0), None);
    assert_eq!(to_bcd(42), Some(0x42));
    assert_eq!(to_bcd(100), None);
    for v in 0..=99 {
        assert_eq!(to_bcd(v).and_then(from_bcd), Some(v));
    }
}

#[test]
fn decode_reads_the_registers() {
    // 2026-11-10 14:05:09, weekday ignored, VL clear.
    let regs = [0x09, 0x05, 0x14, 0x10, 0x02, 0x11, 0x26];
    assert_eq!(decode(regs), Ok(dt(2026, 11, 10, 14, 5, 9)));
}

#[test]
fn decode_masks_unused_bits() {
    let regs = [0x09, 0x85, 0xD4, 0xD0, 0xFA, 0x71, 0x26];
    assert_eq!(decode(regs), Ok(dt(2026, 11, 10, 14, 5, 9)));
}

#[test]
fn parse_http_date_imf_fixdate() {
    let raw = b"Wed, 10 Nov 2026 14:36:44 GMT";
    assert_eq!(parse_http_date(raw), Some(dt(2026, 11, 10, 14, 36, 44)));
    assert_eq!(parse_http_date(b"not a date"), None);
    assert_eq!(parse_http_date(b"10 Nov 2026 14:36:44 PST"), None);
}

#[test]
fn vl_flag_means_not_valid() {
    let regs = [0x89, 0x05, 0x14, 0x10, 0x02, 0x11, 0x26];
    assert_eq!(decode(regs), Err(RtcError::LowVoltage));
    assert!(!cache_usable(decode(regs)));
}

#[test]
fn bad_values_and_unset_clock() {
    assert_eq!(
        decode([0x09, 0x05, 0x24, 0x10, 0x02, 0x11, 0x26]),
        Err(RtcError::BadValue),
        "hour 24"
    );
    assert_eq!(
        decode([0x09, 0x05, 0x14, 0x31, 0x02, 0x11, 0x26]),
        Err(RtcError::BadValue),
        "31 November"
    );
    assert_eq!(
        decode([0x09, 0x05, 0x14, 0x10, 0x02, 0x1A, 0x26]),
        Err(RtcError::BadValue),
        "not BCD"
    );
    assert_eq!(
        decode([0x00, 0x00, 0x00, 0x01, 0x06, 0x01, 0x00]),
        Err(RtcError::NotSet),
        "2000-01-01"
    );
    assert!(cache_usable(decode([
        0x09, 0x05, 0x14, 0x10, 0x02, 0x11, 0x26
    ])));
}

#[test]
fn encode_writes_bcd_and_sunday_first_weekday() {
    assert_eq!(
        encode(dt(2026, 11, 10, 14, 5, 9)),
        Some([0x09, 0x05, 0x14, 0x10, 0x02, 0x11, 0x26])
    );
    assert_eq!(
        encode(dt(2026, 11, 1, 0, 0, 0)).map(|r| r[4]),
        Some(0),
        "Sunday"
    );
    assert_eq!(encode(dt(2100, 1, 1, 0, 0, 0)), None);
    assert_eq!(encode(dt(2026, 2, 29, 0, 0, 0)), None);
}

#[test]
fn summer_time_edges() {
    // 2026: CEST from 29 March 01:00 UTC to 25 October 01:00 UTC.
    assert!(!is_summer_time(dt(2026, 3, 29, 0, 59, 59)));
    assert!(is_summer_time(dt(2026, 3, 29, 1, 0, 0)));
    assert!(is_summer_time(dt(2026, 10, 25, 0, 59, 59)));
    assert!(!is_summer_time(dt(2026, 10, 25, 1, 0, 0)));
    assert!(!is_summer_time(dt(2026, 1, 15, 12, 0, 0)));
    assert!(is_summer_time(dt(2026, 7, 15, 12, 0, 0)));
}

#[test]
fn local_time_adds_the_offset_and_rolls_the_date() {
    assert_eq!(
        to_local(dt(2026, 1, 15, 12, 0, 0)),
        dt(2026, 1, 15, 13, 0, 0)
    );
    assert_eq!(
        to_local(dt(2026, 7, 15, 12, 0, 0)),
        dt(2026, 7, 15, 14, 0, 0)
    );
    assert_eq!(
        to_local(dt(2026, 12, 31, 23, 30, 0)),
        dt(2027, 1, 1, 0, 30, 0)
    );
    assert_eq!(to_local(dt(2026, 6, 30, 22, 0, 0)), dt(2026, 7, 1, 0, 0, 0));
    assert_eq!(
        to_local(dt(2028, 2, 28, 23, 0, 0)),
        dt(2028, 2, 29, 0, 0, 0)
    );
}

#[test]
fn unix_seconds_to_utc() {
    assert_eq!(from_unix(946_684_800), Some(dt(2000, 1, 1, 0, 0, 0)));
    assert_eq!(from_unix(1_794_312_309), Some(dt(2026, 11, 10, 12, 5, 9)));
    assert_eq!(from_unix(1_709_208_000), Some(dt(2024, 2, 29, 12, 0, 0)));
    assert_eq!(from_unix(0), None, "1970 is before 2000");
    assert_eq!(from_unix(4_102_444_800), None, "2100");
}

#[test]
fn errors_have_text() {
    assert_eq!(
        alloc::format!("{}", RtcError::LowVoltage),
        "rtc stopped (VL flag)"
    );
    assert_eq!(
        alloc::format!("{}", RtcError::BadValue),
        "rtc register not valid"
    );
    assert_eq!(alloc::format!("{}", RtcError::NotSet), "rtc not set");
}

#[test]
fn to_unix_known_values() {
    let t = |year, month, day, hour, minute, second| DateTime {
        date: Date { year, month, day },
        time: Time { hour, minute },
        second,
    };
    assert_eq!(to_unix(t(1970, 1, 1, 0, 0, 0)), 0);
    assert_eq!(to_unix(t(2000, 3, 1, 0, 0, 0)), 951_868_800);
    assert_eq!(to_unix(t(2031, 2, 14, 12, 30, 5)), 1_928_838_605);
}

proptest! {
    #[test]
    fn unix_round_trip(secs in 946_684_800u64..4_102_444_800) {
        let t = from_unix(secs).unwrap();
        prop_assert_eq!(to_unix(t), secs);
    }

    #[test]
    fn encode_then_decode_is_the_same(year in 2025u16..2100, month in 1u8..=12, day in 1u8..=31,
                                      hour in 0u8..24, minute in 0u8..60, second in 0u8..60) {
        let t = dt(year, month, day, hour, minute, second);
        if let Some(regs) = encode(t) {
            prop_assert_eq!(decode(regs), Ok(t));
        } else {
            let days = Month { year, month }.days();
            prop_assert!(day > days);
        }
    }
}
