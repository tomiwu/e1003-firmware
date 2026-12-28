use super::*;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use proptest::prelude::*;

fn date(year: u16, month: u8, day: u8) -> Date {
    Date { year, month, day }
}

fn pay(status: PayStatus, due: Date) -> Payment {
    Payment {
        recipient: "R".into(),
        title: "T".into(),
        due: Some(due),
        status,
        amount_gr: Some(100),
        qr: None,
        qr_payload: None,
        test: false,
        month: None,
        qr_valid_until: None,
    }
}

#[test]
fn child_badges() {
    for (text, child, badge) in [
        ("M", Child::M, Some('M')),
        ("A", Child::A, Some('A')),
        ("T", Child::T, Some('T')),
        ("m", Child::Other, None),
        ("", Child::Other, None),
        ("MM", Child::Other, None),
    ] {
        assert_eq!(Child::from_badge(text), child);
        assert_eq!(child.badge(), badge);
    }
    assert_eq!(Child::from_letter('M'), Some(Child::M));
    assert_eq!(Child::from_letter('A'), Some(Child::A));
    assert_eq!(Child::from_letter('T'), Some(Child::T));
    assert_eq!(Child::from_letter('m'), None);
    assert_eq!(Child::from_letter('X'), None);
}

#[test]
fn month_parse_and_length() {
    assert_eq!(
        Month::parse("2031-03"),
        Some(Month {
            year: 2031,
            month: 3
        })
    );
    for bad in [
        "2031-00", "2031-13", "2031-3", "31-03", "2031/03", "20x1-03", "+031-03", "",
    ] {
        assert_eq!(Month::parse(bad), None, "{bad}");
    }
    let days = |y, m| Month { year: y, month: m }.days();
    assert_eq!([days(2031, 1), days(2031, 4), days(2031, 2)], [31, 30, 28]);
    assert_eq!([days(2032, 2), days(2100, 2), days(2000, 2)], [29, 28, 29]);
}

#[test]
fn date_parse_checks_the_day() {
    assert_eq!(Date::parse("2031-03-31"), Some(date(2031, 3, 31)));
    for bad in [
        "2031-04-31",
        "2031-02-29",
        "2031-03-00",
        "2031-03-1",
        "2031-03",
        "2031-03-01x",
    ] {
        assert_eq!(Date::parse(bad), None, "{bad}");
    }
}

#[test]
fn time_parse_ranges() {
    assert_eq!(Time::parse("00:00"), Some(Time { hour: 0, minute: 0 }));
    assert_eq!(
        Time::parse("23:59"),
        Some(Time {
            hour: 23,
            minute: 59
        })
    );
    for bad in ["24:00", "12:60", "7:00", "07-00", "07:0a", ""] {
        assert_eq!(Time::parse(bad), None, "{bad}");
    }
}

#[test]
fn timed_event_needs_a_start_and_end_must_be_valid() {
    let body = |ev: &str| format!(r#"{{"month":"2031-03","events":[{ev}]}}"#);
    let no_start = body(r#"{"date":"2031-03-01","title":"x"}"#);
    assert_eq!(
        parse(no_start.as_bytes()),
        Err(ContractError::Time { index: 0 })
    );
    let bad_end = body(r#"{"date":"2031-03-01","start":"08:00","end":"25:00","title":"x"}"#);
    assert_eq!(
        parse(bad_end.as_bytes()),
        Err(ContractError::Time { index: 0 })
    );
    let empty_end =
        body(r#"{"date":"2031-03-01","start":"08:00","end":"","title":"x","location":""}"#);
    let e = parse(empty_end.as_bytes()).unwrap().events.remove(0);
    assert_eq!((e.end, e.location, e.child), (None, None, Child::Other));
}

#[test]
fn event_with_field_parses_extra_letters_and_stays_optional() {
    let body = |extra: &str| {
        format!(
            r#"{{"month":"2031-03","events":[{{"date":"2031-03-01","start":"15:30","end":"16:30","title":"Wspólne","child":"M"{extra}}}]}}"#
        )
    };
    let with_a = parse(body(r#","with":"A""#).as_bytes())
        .unwrap()
        .events
        .remove(0);
    assert_eq!(with_a.child, Child::M);
    assert_eq!(with_a.with, vec![Child::A]);
    let markers = with_a.markers();
    assert_eq!(markers.as_slice(), &[Child::M, Child::A]);

    let without = parse(body("").as_bytes()).unwrap().events.remove(0);
    assert_eq!(without.child, Child::M);
    assert_eq!(without.with, Vec::<Child>::new());
    assert_eq!(without.markers().as_slice(), &[Child::M]);
}

#[test]
fn event_exam_field_parses_and_stays_optional() {
    let exam = |extra: &str| {
        let body = format!(
            r#"{{"month":"2031-03","events":[{{"date":"2031-03-01","start":"08:00","title":"Sprawdzian","child":"A"{extra}}}]}}"#
        );
        parse(body.as_bytes()).unwrap().events.remove(0).exam
    };
    assert!(exam(r#","exam":true"#));
    assert!(!exam(r#","exam":false"#));
    assert!(!exam(""));
}

#[test]
fn markers_follow_m_a_t_order_from_child_and_with() {
    let e = Event {
        date: date(2031, 3, 1),
        start: Some(Time {
            hour: 15,
            minute: 30,
        }),
        end: Some(Time {
            hour: 16,
            minute: 30,
        }),
        all_day: false,
        title: "x".into(),
        child: Child::A,
        with: vec![Child::T, Child::M],
        location: None,
        exam: false,
    };
    assert_eq!(e.markers().as_slice(), &[Child::M, Child::A, Child::T]);
}

#[test]
fn title_length_limit_counts_characters() {
    let body = |t: &str| {
        format!(
            r#"{{"month":"2031-03","events":[{{"date":"2031-03-01","all_day":true,"title":"{t}"}}]}}"#
        )
    };
    let max: alloc::string::String = core::iter::repeat_n('ż', MAX_TITLE_CHARS).collect();
    assert!(parse(body(&max).as_bytes()).is_ok());
    let long = max + "ż";
    assert_eq!(
        parse(body(&long).as_bytes()),
        Err(ContractError::Title { index: 0 })
    );
}

#[test]
fn payment_overdue_for_each_status_and_due_day() {
    let today = date(2031, 3, 10);
    let yesterday = date(2031, 3, 9);
    let tomorrow = date(2031, 3, 11);
    assert!(pay(PayStatus::Pending, yesterday).is_overdue(today));
    assert!(!pay(PayStatus::Pending, today).is_overdue(today));
    assert!(!pay(PayStatus::Pending, tomorrow).is_overdue(today));
    assert!(!pay(PayStatus::Paid, yesterday).is_overdue(today));
    assert!(!pay(PayStatus::Skipped, yesterday).is_overdue(today));
    assert!(pay(PayStatus::Pending, today).is_drawn());
    assert!(pay(PayStatus::Paid, today).is_drawn());
    assert!(!pay(PayStatus::Skipped, today).is_drawn());
}

#[test]
fn test_flag_of_the_payments_block_marks_every_item() {
    let item =
        r#"{"recipient":"R","title":"T","due":"2031-03-01","status":"pending","amount_gr":1}"#;
    let tested =
        format!(r#"{{"month":"2031-03","payments":{{"test":true,"items":[{item},{item}]}}}}"#);
    let data = parse(tested.as_bytes()).unwrap();
    let items = data.payments().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|p| p.test));
    let live = format!(r#"{{"month":"2031-03","payments":{{"items":[{item}]}}}}"#);
    let data = parse(live.as_bytes()).unwrap();
    assert!(data.payments().unwrap().iter().all(|p| !p.test));
}

#[test]
fn open_means_pending_with_an_amount() {
    let today = date(2031, 3, 10);
    assert!(pay(PayStatus::Pending, today).is_open());
    assert!(
        pay(PayStatus::Pending, date(2031, 3, 1)).is_open(),
        "overdue"
    );
    assert!(!pay(PayStatus::Paid, today).is_open());
    assert!(!pay(PayStatus::Skipped, today).is_open());
    let zero = Payment {
        amount_gr: Some(0),
        ..pay(PayStatus::Pending, today)
    };
    assert!(!zero.is_open());
}

#[test]
fn test_data_has_no_qr_in_live_mode() {
    let p = Payment {
        qr_payload: Some("TEST-ONLY 0000".into()),
        test: true,
        ..pay(PayStatus::Pending, date(2031, 3, 10))
    };
    assert_eq!(p.qr_matrix(DataSource::Live), None);
    assert!(p.qr_matrix(DataSource::Fixture).is_some());
    let live = Payment { test: false, ..p };
    assert!(live.qr_matrix(DataSource::Live).is_some());
}

#[test]
fn bad_payment_status_is_a_widget_warning() {
    let body = r#"{"month":"2031-03","widgets":{"payments":{"items":[{"recipient":"R","title":"T","due":"2031-03-01","status":"overdue","amount_gr":1}]}}}"#;
    let data = parse(body.as_bytes()).unwrap();
    assert_eq!(data.widget_warnings, 1);
    assert_eq!(data.widgets, Some(Widgets::default()));
}

#[test]
fn errors_display() {
    let all = [
        ContractError::TooBig { len: 1 },
        ContractError::Json { line: 1, column: 2 },
        ContractError::Version { v: 2 },
        ContractError::Month,
        ContractError::Date { index: 3 },
        ContractError::Time { index: 4 },
        ContractError::Title { index: 5 },
    ];
    for e in all {
        assert_ne!(e.to_string(), "");
    }
}

proptest! {
    #[test]
    fn valid_events_round_trip(
        day in 1u8..=31,
        hour in 0u8..24,
        minute in 0u8..60,
        title in "[a-zA-Z0-9 ąęłóśżźćń]{1,40}",
        child in prop::sample::select(vec!["M", "A", "T", "Z"]),
        all_day in any::<bool>(),
    ) {
        let json = format!(
            r#"{{"month":"2031-03","events":[{{"date":"2031-03-{day:02}","start":"{hour:02}:{minute:02}","all_day":{all_day},"title":"{title}","child":"{child}"}}]}}"#
        );
        let e = parse(json.as_bytes()).unwrap().events.remove(0);
        prop_assert_eq!(e.date, date(2031, 3, day));
        prop_assert_eq!(e.start, (!all_day).then_some(Time { hour, minute }));
        prop_assert_eq!(e.title, title);
        prop_assert_eq!(e.child, Child::from_badge(child));
    }
}

const SERVER_ITEM: &str =
    r#"{"recipient":"R","title":"T","due":"2031-03-10","status":"due","amount_gr":100}"#;

fn server_qr() -> (u32, String) {
    crate::qr::tests::hex_bits("TEST-ONLY 0000")
}

fn payments_body(items: &[&str], qr: Option<&str>) -> String {
    let qr = qr.map(|q| format!(r#","qr":{q}"#)).unwrap_or_default();
    format!(
        r#"{{"month":"2031-03","payments":{{"items":[{}]{qr}}}}}"#,
        items.join(",")
    )
}

#[test]
fn server_qr_stays_on_the_block_and_is_not_attached_at_parse() {
    let (size, bits) = server_qr();
    let qr = format!(r#"{{"size":{size},"bits":"{bits}"}}"#);
    let paid = SERVER_ITEM.replace(r#""status":"due""#, r#""status":"paid""#);
    let body = payments_body(&[&paid, SERVER_ITEM, SERVER_ITEM], Some(&qr));
    let data = parse(body.as_bytes()).unwrap();
    let items = data.payments().unwrap();
    assert!(
        items.iter().all(|p| p.qr.is_none()),
        "no item gets the block matrix"
    );
    let w = data.widgets.as_ref().unwrap();
    assert_eq!(
        w.payments_qr,
        Some(crate::qr::encode_payload("TEST-ONLY 0000").unwrap())
    );
    assert_eq!(data.widget_warnings, 0);
}

#[test]
fn server_qr_on_the_block_does_not_touch_an_item_qr() {
    let (size, bits) = server_qr();
    let qr = format!(r#"{{"size":{size},"bits":"{bits}"}}"#);
    let own = SERVER_ITEM.replace('}', r#","qr_payload":"OWN 1"}"#);
    let body = payments_body(&[&own, SERVER_ITEM], Some(&qr));
    let data = parse(body.as_bytes()).unwrap();
    let items = data.payments().unwrap();
    assert_eq!(items[0].qr_payload.as_deref(), Some("OWN 1"));
    assert!(items.iter().all(|p| p.qr.is_none()));
    assert!(data.widgets.as_ref().unwrap().payments_qr.is_some());
}

#[test]
fn missing_server_qr_leaves_no_qr_and_no_warning() {
    let data = parse(payments_body(&[SERVER_ITEM], None).as_bytes()).unwrap();
    assert_eq!(data.payments().unwrap()[0].qr, None);
    assert_eq!(data.widget_warnings, 0);
}

#[test]
fn bad_server_qr_is_dropped_with_a_warning_and_the_list_stays() {
    let (size, bits) = server_qr();
    let cut = &bits[..bits.len() - 2];
    for qr in [
        format!(r#"{{"size":{size},"bits":"{cut}"}}"#),
        format!(r#"{{"size":{size},"bits":"zz{bits}"}}"#),
        format!(r#"{{"size":20,"bits":"{bits}"}}"#),
        format!(r#"{{"size":{size}}}"#),
        r#""text""#.to_string(),
    ] {
        let data = parse(payments_body(&[SERVER_ITEM], Some(&qr)).as_bytes()).unwrap();
        let items = data.payments().unwrap();
        assert_eq!(items.len(), 1, "{qr}");
        assert_eq!(items[0].qr, None, "{qr}");
        assert_eq!(data.widget_warnings, 1, "{qr}");
    }
}
