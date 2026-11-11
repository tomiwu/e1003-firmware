use alloc::boxed::Box;

use super::*;
use crate::clock::{self, DateTime, RtcError};
use crate::contract::{Data, Date, parse};
use crate::framebuffer::FrameBuffer;
use crate::home::{BootView, Home};
use crate::layout::Rect;
use crate::offline_screen::{OfflineView, draw as draw_offline};
use crate::status::fnv1a;

const VALID: DateTime = DateTime {
    date: Date {
        year: 2026,
        month: 11,
        day: 10,
    },
    time: crate::contract::Time {
        hour: 14,
        minute: 36,
    },
    second: 44,
};

const CACHE_BODY: &[u8] = br#"{"v":1,"month":"2026-11","events":[
{"date":"2026-11-10","start":"09:00","title":"Invented","child":"M"}]}"#;

fn vl_regs() -> [u8; 7] {
    [0x89, 0x05, 0x14, 0x10, 0x02, 0x11, 0x26]
}

#[test]
fn from_utc_matches_rtc_ok() {
    let ts = TimeSource::from_utc(Some(VALID));
    assert_eq!(ts, TimeSource::from_rtc(Ok(VALID)));
    assert_eq!(TimeSource::from_utc(None), TimeSource::unset());
}

#[test]
fn vl_rtc_means_unknown_time_and_no_today() {
    let ts = TimeSource::from_rtc(clock::decode(vl_regs()));
    assert!(ts.is_unknown());
    assert_eq!(ts.today(), None);
    assert!(!ts.cache_ok());
}

#[test]
fn vl_with_sntp_sets_utc_and_rtc_write_flag() {
    let ts = TimeSource::from_rtc(clock::decode(vl_regs()));
    let (ts, wrote_rtc) = ts.apply_sntp(Some(VALID));
    assert_eq!(ts.utc(), Some(VALID));
    assert!(wrote_rtc);
    assert_eq!(
        ts.today(),
        Some(Date {
            year: 2026,
            month: 11,
            day: 10,
        })
    );
}

#[test]
fn clear_vl_rtc_is_used_without_sntp() {
    let ts = TimeSource::from_rtc(Ok(VALID));
    let (ts, wrote_rtc) = ts.apply_sntp(None);
    assert_eq!(ts.utc(), Some(VALID));
    assert!(!wrote_rtc);
}

#[test]
fn valid_rtc_with_sntp_writes_rtc_for_drift() {
    let ts = TimeSource::from_rtc(Ok(VALID));
    let sntp = DateTime {
        date: Date {
            year: 2026,
            month: 11,
            day: 10,
        },
        time: crate::contract::Time {
            hour: 14,
            minute: 37,
        },
        second: 1,
    };
    let (ts, wrote_rtc) = ts.apply_sntp(Some(sntp));
    assert_eq!(ts.utc(), Some(sntp));
    assert!(wrote_rtc);
}

const HTTP_DATE: DateTime = DateTime {
    date: Date {
        year: 2026,
        month: 11,
        day: 10,
    },
    time: crate::contract::Time {
        hour: 13,
        minute: 37,
    },
    second: 44,
};

#[test]
fn picker_valid_rtc_uses_rtc_before_sntp() {
    let ts = TimeSource::from_rtc(Ok(VALID));
    assert!(fetch_before_sntp(ts));
    assert_eq!(sntp_wait_cap_s(ts), 0);
    assert_eq!(utc_for_fetch(ts), Some(VALID));
    assert_eq!(after_wifi_sync(ts, None, Some(HTTP_DATE)), ts);
}

#[test]
fn picker_invalid_rtc_waits_then_uses_sntp() {
    let ts = TimeSource::from_rtc(clock::decode(vl_regs()));
    assert!(!fetch_before_sntp(ts));
    assert_eq!(sntp_wait_cap_s(ts), SNTP_WAIT_CAP_S);
    let synced = after_wifi_sync(ts, Some(VALID), None);
    assert_eq!(synced.utc(), Some(VALID));
}

#[test]
fn picker_invalid_rtc_uses_http_date_only() {
    let ts = TimeSource::from_rtc(clock::decode(vl_regs()));
    let synced = after_wifi_sync(ts, None, Some(HTTP_DATE));
    assert_eq!(synced.utc(), Some(HTTP_DATE));
}

#[test]
fn picker_sntp_late_after_valid_rtc_fetch() {
    let ts = TimeSource::from_rtc(Ok(VALID));
    assert_eq!(utc_for_fetch(ts), Some(VALID));
    let late = DateTime { second: 5, ..VALID };
    let (after, wrote) = ts.apply_sntp(Some(late));
    assert_eq!(after.utc(), Some(late));
    assert!(wrote);
}

#[test]
fn sntp_overrides_bad_rtc_without_vl() {
    let bad = DateTime {
        date: Date {
            year: 2020,
            month: 1,
            day: 1,
        },
        time: crate::contract::Time { hour: 0, minute: 0 },
        second: 0,
    };
    let ts = TimeSource::from_rtc(Err(RtcError::NotSet));
    let (ts, wrote_rtc) = ts.apply_sntp(Some(bad));
    assert_eq!(ts.utc(), Some(bad));
    assert!(wrote_rtc);
}

#[test]
fn invalid_time_uses_time_not_set_not_the_calendar() {
    let data = parse(CACHE_BODY).unwrap();
    let ts = TimeSource::from_rtc(clock::decode(vl_regs()));
    assert_eq!(
        paint_kind(ts, Some(&data)),
        PaintKind::TimeNotSet,
        "never draw month 1"
    );
    let unknown_fb = render_paint(ts, Some(&data), false);
    let known = TimeSource::from_rtc(Ok(VALID));
    let calendar_fb = render_paint(known, Some(&data), false);
    let grid = Rect::new(crate::layout::GRID_X, crate::layout::GRID_Y, 623, 912);
    assert!(
        dark_pixels(&calendar_fb, grid) > dark_pixels(&unknown_fb, grid) + 80,
        "no month grid when time is unknown"
    );
}

#[test]
fn valid_time_with_cache_paints_the_calendar() {
    let data = parse(CACHE_BODY).unwrap();
    let ts = TimeSource::from_rtc(Ok(VALID));
    assert_eq!(paint_kind(ts, Some(&data)), PaintKind::Calendar);
    let fb = render_paint(ts, Some(&data), false);
    assert!(
        dark_pixels(&fb, Rect::new(0, 114, 680, 800)) > 100,
        "grid ink"
    );
}

#[test]
fn time_valid_after_unknown_changes_the_frame_hash() {
    let data = parse(CACHE_BODY).unwrap();
    let unknown = TimeSource::from_rtc(clock::decode(vl_regs()));
    let known = TimeSource::from_rtc(Ok(VALID));
    let hash = fnv1a(CACHE_BODY);
    let before = frame_hash(unknown, &data, hash, false);
    let after = frame_hash(known, &data, hash, false);
    assert_ne!(before, after);
    assert!(redraw_after_time_valid(unknown, known, before, after));
}

fn dark_pixels(fb: &FrameBuffer<Box<[u8]>>, r: Rect) -> usize {
    use embedded_graphics_core::pixelcolor::GrayColor;
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?))
        .filter(|p| p.luma() < 15)
        .count()
}

fn render_paint(ts: TimeSource, data: Option<&Data>, offline: bool) -> FrameBuffer<Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    match paint_kind(ts, data) {
        PaintKind::TimeNotSet | PaintKind::OfflineNoData => {
            draw_offline(
                &mut fb,
                OfflineView {
                    utc: ts.utc(),
                    offline,
                    dot: false,
                    battery: None,
                },
            );
        }
        PaintKind::Calendar => {
            let Some(data) = data else {
                return fb;
            };
            let utc = ts.utc().expect("calendar needs time");
            let home = Home::at_boot(
                data,
                &BootView {
                    utc,
                    last_good: clock::to_unix(utc),
                    offline,
                    dot: false,
                    battery: None,
                },
            );
            return home.render();
        }
    }
    fb
}
