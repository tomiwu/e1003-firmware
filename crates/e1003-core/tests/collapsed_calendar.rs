//! Issue 155: collapsed paint logs, slot view, and QR decode.

use e1003_core::contract::DataSource;
use std::sync::{Mutex, Once};

use embedded_graphics_core::pixelcolor::GrayColor;

use e1003_core::contract::{Date, Time, parse};
use e1003_core::home::Home;
use e1003_core::home::collapsed::QR_BOX_MIN;
use e1003_core::layout::TODAY_BUTTON;
use e1003_core::payment_list::Overlay;
use e1003_core::slot::{SlotState, SlotView};
use e1003_core::status::StatusIcons;
use log::{LevelFilter, Log, Metadata, Record};

macro_rules! fixture {
    ($path:literal) => {
        include_bytes!(concat!("fixtures/", $path))
    };
}

const PAYLOAD: &str = "TEST-ONLY 0000";

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

struct Capture(Mutex<Vec<String>>);

static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));
static LOG_INIT: Once = Once::new();
/// One log capture for the whole binary: tests must not run the capture at the same time.
static CAPTURE_LOCK: Mutex<()> = Mutex::new(());

impl Log for Capture {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        if let Ok(mut lines) = self.0.lock() {
            lines.push(format!("{}", record.args()));
        }
    }

    fn flush(&self) {}
}

fn reset_capture() {
    LOG_INIT.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(LevelFilter::Debug);
    });
    if let Ok(mut lines) = CAPTURE.0.lock() {
        lines.clear();
    }
}

fn home(data: &e1003_core::contract::Data) -> Home<'_> {
    Home {
        data,
        today: TODAY,
        now: Time {
            hour: 10,
            minute: 30,
        },
        month: TODAY.month(),
        selected: TODAY,
        slot: SlotState::default(),
        overlay: Overlay::None,
        hold: 0,
        icons: StatusIcons::default(),
        battery: Some(80),
        dot: false,
        source: DataSource::Live,
    }
}

fn decode_qr(
    fb: &e1003_core::framebuffer::FrameBuffer<Box<[u8]>>,
    x0: u16,
    y0: u16,
    side: u16,
) -> Vec<String> {
    let side = usize::from(side);
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
        let Ok(px) = u16::try_from(x) else {
            return 0;
        };
        let Ok(py) = u16::try_from(y) else {
            return 0;
        };
        let level = fb.pixel(x0.saturating_add(px), y0.saturating_add(py));
        level.map_or(0, |p| p.luma() * 17)
    });
    img.detect_grids()
        .iter()
        .filter_map(|g| g.decode().ok().map(|(_, text)| text))
        .collect()
}

#[test]
fn no_payment_paint_logs_full_month() {
    let _guard = CAPTURE_LOCK.lock().unwrap();
    reset_capture();
    let data = parse(fixture!("valid/no-payment.json")).unwrap();
    let _ = home(&data).render();
    let lines = CAPTURE.0.lock().map(|v| v.join("\n")).unwrap_or_default();
    assert!(lines.contains("calendar: full-month"));
}

#[test]
fn payment_due_collapses_slot_and_hides_payload_in_logs() {
    let _guard = CAPTURE_LOCK.lock().unwrap();
    reset_capture();
    let data = parse(fixture!("valid/payment-due.json")).unwrap();
    let h = home(&data);
    assert!(h.due_payment().is_some());
    assert_eq!(h.view(), SlotView::Quote);
    let fb = h.render();
    let lines = CAPTURE.0.lock().map(|v| v.join("\n")).unwrap_or_default();
    assert!(lines.contains("calendar: collapsed"));
    assert!(!lines.contains(PAYLOAD), "log leak: {lines}");
    let pay = h.due_payment().unwrap();
    let mut measure = e1003_core::framebuffer::FrameBuffer::new_boxed();
    // Home always reserves the under-grid today button; measure with the same rule.
    let layout =
        e1003_core::home::collapsed::draw(&mut measure, pay, TODAY, TODAY, true, DataSource::Live);
    let qr = layout.qr.expect("QR above today button");
    assert!(qr.h >= i32::from(QR_BOX_MIN));
    assert!(
        qr.y + qr.h <= TODAY_BUTTON.y,
        "QR stays above the today button"
    );
    let side = u16::try_from(qr.h).unwrap();
    assert_eq!(
        decode_qr(
            &fb,
            u16::try_from(qr.x).unwrap(),
            u16::try_from(qr.y).unwrap(),
            side
        ),
        [PAYLOAD]
    );
}

#[test]
fn payment_due_qr_fits_above_today_button_on_another_day() {
    let data = parse(fixture!("valid/payment-due.json")).unwrap();
    let pay = home(&data).due_payment().unwrap();
    let other = Date {
        year: 2031,
        month: 3,
        day: 12,
    };
    let mut measure = e1003_core::framebuffer::FrameBuffer::new_boxed();
    let layout =
        e1003_core::home::collapsed::draw(&mut measure, pay, other, TODAY, true, DataSource::Live);
    let qr = layout.qr.expect("QR fits above the today button");
    assert!(qr.y + qr.h <= TODAY_BUTTON.y);
    assert!(qr.h >= i32::from(QR_BOX_MIN));
    let mut shown = home(&data);
    shown.selected = other;
    let fb = shown.render();
    assert_eq!(
        decode_qr(
            &fb,
            u16::try_from(qr.x).unwrap(),
            u16::try_from(qr.y).unwrap(),
            u16::try_from(qr.h).unwrap()
        ),
        [PAYLOAD]
    );
}
