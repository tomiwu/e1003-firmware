//! Issue 154: parse extensions, `due_payment` and log privacy for payment fixtures.

use std::sync::{Mutex, Once};

use e1003_core::contract::{Date, PayStatus, parse};
use e1003_core::home::due_payment;
use log::{LevelFilter, Log, Metadata, Record};

macro_rules! fixture {
    ($path:literal) => {
        include_bytes!(concat!("fixtures/", $path))
    };
}

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

struct Capture(Mutex<Vec<String>>);

static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));
static LOG_INIT: Once = Once::new();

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

fn payments(data: &e1003_core::contract::Data) -> &[e1003_core::contract::Payment] {
    data.widgets
        .as_ref()
        .and_then(|w| w.payments.as_deref())
        .unwrap_or(&[])
}

#[test]
fn top_level_payments_with_due_status_parse_as_pending() {
    let data = parse(fixture!("valid/payment-due.json")).unwrap();
    let pay = payments(&data).first().expect("one payment");
    assert_eq!(pay.status, PayStatus::Pending);
    assert_eq!(
        pay.qr_payload.as_deref(),
        Some("TEST-ONLY 0000"),
        "qr_payload is stored"
    );
    assert_eq!(pay.amount_gr, 24_500);
}

#[test]
fn qr_payload_empty_or_missing_is_none() {
    let body = br#"{"month":"2031-03","payments":{"items":[{"recipient":"R","title":"T","due":"2031-03-10","status":"pending","amount_gr":1,"qr_payload":""}]}}"#;
    let data = parse(body).unwrap();
    assert_eq!(payments(&data)[0].qr_payload, None);

    let old = br#"{"month":"2031-03","widgets":{"payments":{"items":[{"recipient":"R","title":"T","due":"2031-03-10","status":"pending","amount_gr":1}]}}}"#;
    let data = parse(old).unwrap();
    assert_eq!(payments(&data)[0].qr_payload, None);
}

#[test]
fn widgets_payments_win_over_top_level() {
    let body = br#"{"month":"2031-03","payments":{"items":[{"recipient":"R","title":"Top","due":"2031-03-10","status":"due","amount_gr":9}]},"widgets":{"payments":{"items":[{"recipient":"R","title":"Widget","due":"2031-03-10","status":"pending","amount_gr":1}]}}}"#;
    let data = parse(body).unwrap();
    assert_eq!(payments(&data)[0].title, "Widget");
}

#[test]
fn due_payment_fixture_cases() {
    let none = parse(fixture!("valid/no-payment.json")).unwrap();
    assert_eq!(due_payment(payments(&none), TODAY), None);

    let due = parse(fixture!("valid/payment-due.json")).unwrap();
    let picked = due_payment(payments(&due), TODAY).expect("payment-due fixture");
    assert_eq!(picked.title, "Składka testowa");
}

#[test]
fn due_payment_filters_status_amount_and_date() {
    let body = |status: &str, amount: u64, due: &str| {
        format!(
            r#"{{"month":"2031-03","payments":{{"items":[{{"recipient":"R","title":"T","due":"{due}","status":"{status}","amount_gr":{amount}}}]}}}}"#
        )
    };
    let picked = |s: &str, a: u64, d: &str| {
        let data = parse(body(s, a, d).as_bytes()).unwrap();
        due_payment(payments(&data), TODAY).is_some()
    };

    assert!(!picked("paid", 100, "2031-03-09"));
    assert!(!picked("skipped", 100, "2031-03-09"));
    assert!(!picked("pending", 0, "2031-03-10"));
    assert!(!picked("due", 100, "2031-03-11"));
    assert!(picked("due", 100, "2031-03-10"));
    assert!(picked("pending", 100, "2031-03-09"));
}

#[test]
fn due_payment_prefers_qr_payload_on_equal_due_day() {
    let body = br#"{"month":"2031-03","payments":{"items":[
      {"recipient":"R","title":"No qr","due":"2031-03-09","status":"pending","amount_gr":1},
      {"recipient":"R","title":"With payload","due":"2031-03-09","status":"due","amount_gr":1,"qr_payload":"TEST-ONLY 0000"}
    ]}}"#;
    let data = parse(body).unwrap();
    let picked = due_payment(payments(&data), TODAY).unwrap();
    assert_eq!(picked.title, "With payload");
}

#[test]
fn parse_and_summary_log_hides_qr_payload_content() {
    reset_capture();
    let _data = parse(fixture!("valid/payment-due.json")).unwrap();
    let lines = CAPTURE.0.lock().map(|v| v.join("\n")).unwrap_or_default();
    assert!(
        !lines.contains("TEST-ONLY 0000"),
        "log must not contain the payload text: {lines}"
    );
    assert!(
        !lines.contains("qr_payload TEST-ONLY"),
        "log must not pair qr_payload with the value: {lines}"
    );
}
