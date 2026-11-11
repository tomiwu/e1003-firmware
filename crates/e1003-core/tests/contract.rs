//! Contract tests: the parser reads the invented fixtures.
use e1003_core::contract::{Child, ContractError, Date, MAX_BODY, PayStatus, Time, parse};

macro_rules! fixture {
    ($path:literal) => {
        include_bytes!(concat!("fixtures/", $path))
    };
}

#[test]
fn month_with_events_parses_and_ignores_unknown_fields() {
    let data = parse(fixture!("valid/month-with-events.json")).unwrap();
    assert_eq!((data.v, data.month.year, data.month.month), (1, 2031, 3));
    assert_eq!(data.events.len(), 4);
    let swim = &data.events[1];
    assert_eq!(
        swim.start,
        Some(Time {
            hour: 16,
            minute: 30
        })
    );
    assert_eq!(
        swim.end,
        Some(Time {
            hour: 17,
            minute: 30
        })
    );
    assert_eq!(swim.location.as_deref(), Some("Hala sportowa"));
    assert_eq!(swim.child, Child::A);
}

#[test]
fn month_with_events_reads_optional_fields_and_children() {
    let data = parse(fixture!("valid/month-with-events.json")).unwrap();
    assert_eq!(data.events[2].end, None);
    assert_eq!(data.events[2].child, Child::T);
    assert_eq!(data.events[3].child, Child::Other);
    assert_eq!(data.events[3].title, "Zażółć gęślą jaźń");
    assert!(!data.stale);
    assert_eq!(data.widgets, None);
}

#[test]
fn shared_events_parse_with_and_without_with() {
    let data = parse(fixture!("valid/shared-events.json")).unwrap();
    assert_eq!(data.events.len(), 2);
    let shared = &data.events[0];
    assert_eq!(shared.child, Child::M);
    assert_eq!(shared.with, vec![Child::A]);
    assert_eq!(shared.markers().as_slice(), &[Child::M, Child::A]);
    let alone = &data.events[1];
    assert_eq!(alone.child, Child::T);
    assert_eq!(alone.with, Vec::<Child>::new());
    assert_eq!(alone.markers().as_slice(), &[Child::T]);
}

#[test]
fn empty_month_parses_with_version_1() {
    let data = parse(fixture!("valid/empty-month.json")).unwrap();
    assert_eq!(data.v, 1);
    assert_eq!(data.events, vec![]);
}

#[test]
fn all_day_event_on_a_leap_day_has_no_times() {
    let data = parse(fixture!("valid/all-day.json")).unwrap();
    let e = &data.events[0];
    assert!(e.all_day);
    assert_eq!((e.start, e.end), (None, None));
    assert_eq!(
        e.date,
        Date {
            year: 2032,
            month: 2,
            day: 29
        }
    );
}

#[test]
fn multi_day_event_is_one_row_per_day() {
    let data = parse(fixture!("valid/multi-day.json")).unwrap();
    let days: Vec<u8> = data.events.iter().map(|e| e.date.day).collect();
    assert_eq!(days, vec![1, 2, 3]);
}

#[test]
fn stale_flag_is_read() {
    assert!(parse(fixture!("valid/stale.json")).unwrap().stale);
}

#[test]
fn widgets_parse_per_block() {
    let data = parse(fixture!("valid/widgets.json")).unwrap();
    let w = data.widgets.unwrap();
    assert_eq!(data.widget_warnings, 0);
    assert_eq!(w.quote.unwrap().author, "Autor Testowy");
    let pay = w.payments.unwrap();
    let status: Vec<PayStatus> = pay.iter().map(|p| p.status).collect();
    assert_eq!(
        status,
        vec![PayStatus::Pending, PayStatus::Paid, PayStatus::Skipped]
    );
    assert_eq!(pay[0].amount_gr, 45_000);
    assert_eq!(pay.iter().filter(|p| p.is_drawn()).count(), 2);
}

#[test]
fn bad_widget_blocks_become_none_with_warnings() {
    let data = parse(fixture!("valid/bad-widgets.json")).unwrap();
    let w = data.widgets.unwrap();
    assert_eq!((w.quote, w.payments), (None, None));
    assert_eq!(data.widget_warnings, 2);
    assert_eq!(data.events.len(), 1);
}

#[test]
fn invalid_fixtures_give_typed_errors() {
    assert_eq!(
        parse(fixture!("invalid/bad-month.json")),
        Err(ContractError::Month)
    );
    assert_eq!(
        parse(fixture!("invalid/bad-time.json")),
        Err(ContractError::Time { index: 1 })
    );
    assert_eq!(
        parse(fixture!("invalid/date-not-in-month.json")),
        Err(ContractError::Date { index: 0 })
    );
    assert_eq!(
        parse(fixture!("invalid/empty-title.json")),
        Err(ContractError::Title { index: 0 })
    );
    assert_eq!(
        parse(fixture!("invalid/version-2.json")),
        Err(ContractError::Version { v: 2 })
    );
    assert!(matches!(
        parse(fixture!("invalid/not-json.json")),
        Err(ContractError::Json { .. })
    ));
}

#[test]
fn too_big_body_is_rejected_before_parsing() {
    let mut body = br#"{"month":"2031-03","events":[],"pad":""#.to_vec();
    body.resize(MAX_BODY + 1 - 2, b'x');
    body.extend_from_slice(b"\"}");
    assert_eq!(body.len(), MAX_BODY + 1);
    assert_eq!(
        parse(&body),
        Err(ContractError::TooBig { len: MAX_BODY + 1 })
    );
    body.truncate(MAX_BODY - 2);
    body.extend_from_slice(b"\"}");
    assert!(parse(&body).is_ok());
}
