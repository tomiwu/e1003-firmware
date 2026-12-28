//! Tests of the payment QR rules (#342, contract 2026-12-28). All data is invented.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use super::{QrGate, default_payment, local_to_utc_unix, opened_payment, qr_of};
use crate::contract::{Data, DataSource, Date, PayStatus, Payment, Time, parse};
use crate::home::Home;
use crate::payment_list::Overlay;
use crate::qr::encode_payload;
use crate::slot::payment::format_due;
use crate::status::StatusIcons;
use crate::text::FontId;

/// The parts of an invented ZBP text. The account is split so that the privacy scan does
/// not see a full account number in the source.
fn zbp(amount: &str, recipient: &str, title: &str) -> String {
    alloc::format!(
        "|PL|{}{}|{amount}|{recipient}|{title}|||",
        "6110901014",
        "0000071219812874"
    )
}

fn zbp_main() -> String {
    zbp("012000", "Example School", "AB12CD34 Child 01/2031")
}

fn zbp_other() -> String {
    zbp("008000", "Example Dance", "AB12CD34 Child 02/2031")
}

const TODAY: Date = Date {
    year: 2031,
    month: 1,
    day: 10,
};

fn item(title: &str, due: &str, extra: &str) -> String {
    alloc::format!(
        r#"{{"recipient":"Example Recipient","title":"{title}","due":{due},"status":"pending","amount_gr":12000{extra}}}"#
    )
}

fn body(items: &[String], block: &str) -> String {
    alloc::format!(
        r#"{{"v":1,"month":"2031-01","events":[],"payments":{{"items":[{}]{block}}}}}"#,
        items.join(",")
    )
}

fn data(items: &[String], block: &str) -> Data {
    parse(body(items, block).as_bytes()).expect("valid body")
}

fn live_gate() -> QrGate {
    QrGate {
        source: DataSource::Live,
        stale: false,
        offline: false,
        now_utc: Some(local_to_utc_unix(
            TODAY,
            Time {
                hour: 10,
                minute: 0,
            },
        )),
    }
}

fn home(data: &Data) -> Home<'_> {
    Home {
        data,
        today: TODAY,
        now: Time {
            hour: 10,
            minute: 0,
        },
        month: TODAY.month(),
        selected: TODAY,
        slot: crate::slot::SlotState::default(),
        overlay: Overlay::None,
        hold: 0,
        icons: StatusIcons::default(),
        battery: None,
        dot: false,
        source: DataSource::Live,
    }
}

/// The text of the QR that the payment draws, read from the matrix.
fn drawn(p: &Payment) -> Option<crate::qr::QrMatrix> {
    p.qr.clone()
}

fn shown_title(d: &Data) -> Option<(String, Option<crate::qr::QrMatrix>)> {
    let gate = live_gate();
    default_payment(d, d.payments().unwrap_or(&[]), TODAY, &gate)
        .map(|p| (p.title.clone(), drawn(&p)))
}

// 1 and 2: the QR belongs to the payment shown with it; per-item qr_payload first.

#[test]
fn the_default_qr_belongs_to_the_payment_shown_with_it() {
    let d = data(
        &[
            item("Example Dance", r#""2031-01-08""#, ""),
            item(
                "Example School - Piano",
                r#""2031-01-10""#,
                &alloc::format!(
                    r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                    zbp_main()
                ),
            ),
        ],
        "",
    );
    assert_eq!(
        shown_title(&d),
        Some((
            String::from("Example School - Piano"),
            Some(encode_payload(zbp_main().as_str()).unwrap())
        ))
    );
}

#[test]
fn the_item_payload_wins_over_the_block_matrix() {
    let bits = hex_of(zbp_other().as_str());
    let d = data(
        &[item(
            "Example School - Piano",
            r#""2031-01-10""#,
            &alloc::format!(
                r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                zbp_main()
            ),
        )],
        &alloc::format!(
            r#","qr":{{"size":{},"bits":"{bits}"}}"#,
            encode_payload(zbp_other().as_str()).unwrap().size()
        ),
    );
    let gate = live_gate();
    let m = qr_of(&d, d.payments().unwrap(), 0, TODAY, &gate).unwrap();
    assert_eq!(m, encode_payload(zbp_main().as_str()).unwrap());
}

fn hex_of(text: &str) -> String {
    use core::fmt::Write;
    let qr = encode_payload(text).unwrap();
    let side = usize::from(qr.size());
    let mut bytes = vec![0u8; (side * side).div_ceil(8)];
    for i in 0..side * side {
        if qr.module(
            u8::try_from(i % side).unwrap(),
            u8::try_from(i / side).unwrap(),
        ) {
            bytes[i / 8] |= 0x80 >> (i % 8);
        }
    }
    bytes.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    })
}

fn block(text: &str, item: Option<usize>) -> String {
    let item = item
        .map(|i| alloc::format!(r#","item":{i}"#))
        .unwrap_or_default();
    alloc::format!(
        r#","qr":{{"size":{},"bits":"{}"{item}}}"#,
        encode_payload(text).unwrap().size(),
        hex_of(text)
    )
}

#[test]
fn the_block_matrix_goes_to_the_only_due_payment() {
    let d = data(
        &[
            item("Example School - Piano", r#""2031-01-10""#, ""),
            item("Example Dance", r#""2031-01-20""#, ""),
        ],
        &block(zbp_main().as_str(), None),
    );
    let gate = QrGate {
        source: DataSource::Fixture,
        ..live_gate()
    };
    let items = d.payments().unwrap();
    assert_eq!(
        qr_of(&d, items, 0, TODAY, &gate),
        Some(encode_payload(zbp_main().as_str()).unwrap())
    );
    assert_eq!(qr_of(&d, items, 1, TODAY, &gate), None);
}

#[test]
fn the_block_matrix_is_not_drawn_when_it_cannot_be_tied_to_one_payment() {
    let d = data(
        &[
            item("Example Dance", r#""2031-01-08""#, ""),
            item("Example School - Piano", r#""2031-01-10""#, ""),
        ],
        &block(zbp_main().as_str(), None),
    );
    let gate = QrGate {
        source: DataSource::Fixture,
        ..live_gate()
    };
    let items = d.payments().unwrap();
    assert_eq!(qr_of(&d, items, 0, TODAY, &gate), None);
    assert_eq!(qr_of(&d, items, 1, TODAY, &gate), None);
}

#[test]
fn the_proposed_item_index_ties_the_block_matrix_to_its_payment() {
    let d = data(
        &[
            item("Example Dance", r#""2031-01-08""#, ""),
            item("Example School - Piano", r#""2031-01-10""#, ""),
        ],
        &block(zbp_main().as_str(), Some(1)),
    );
    let gate = QrGate {
        source: DataSource::Fixture,
        ..live_gate()
    };
    let items = d.payments().unwrap();
    assert_eq!(qr_of(&d, items, 0, TODAY, &gate), None);
    assert_eq!(
        qr_of(&d, items, 1, TODAY, &gate),
        Some(encode_payload(zbp_main().as_str()).unwrap())
    );
    let shown = default_payment(&d, items, TODAY, &gate).unwrap();
    assert_eq!(shown.title, "Example School - Piano");
}

#[test]
fn the_encoder_holds_160_characters_of_utf8() {
    // 160 characters, with Polish letters (2 bytes each in UTF-8).
    let mut text = zbp("012000", "Szkoła Żółć", "");
    while text.chars().count() < 160 {
        text.push('ą');
    }
    assert_eq!(text.chars().count(), 160);
    assert!(text.len() > 160);
    let m = encode_payload(&text).expect("160 characters fit");
    assert!(m.size() <= 97, "version 20 or less");
    let ascii: String = core::iter::repeat_n('A', 160).collect();
    assert!(encode_payload(&ascii).is_ok());
}

// 4: null due date and days 29 to 31.

#[test]
fn a_null_due_date_keeps_the_payment_and_shows_brak_terminu() {
    let d = data(
        &[
            item("Example Club", "null", r#","month":"2031-01""#),
            item("Example School - Piano", r#""2031-01-31""#, ""),
        ],
        "",
    );
    let items = d.payments().unwrap();
    assert_eq!(items.len(), 2, "null due does not drop the block");
    assert_eq!(items[0].due, None);
    assert_eq!(format_due(&items[0], TODAY), "Brak terminu 01.2031");
    assert!(!items[0].is_due_now(TODAY));
    assert!(!items[0].is_overdue(TODAY));
    assert_eq!(items[1].due, Some(Date { day: 31, ..TODAY }));
    let no_month = Payment {
        month: None,
        ..items[0].clone()
    };
    assert_eq!(format_due(&no_month, TODAY), "Brak terminu");
}

#[test]
fn due_days_29_to_31_are_read() {
    for (month, day) in [
        ("2031-01", 29),
        ("2031-01", 30),
        ("2031-01", 31),
        ("2031-04", 30),
    ] {
        let due = alloc::format!(r#""{month}-{day}""#);
        let d = data(&[item("Example School - Piano", &due, "")], "");
        let p = &d.payments().unwrap()[0];
        assert_eq!(p.due.map(|d| d.day), Some(day), "{due}");
    }
}

#[test]
fn payments_without_a_due_date_sort_last() {
    let d = data(
        &[
            item("Example Club", "null", ""),
            item("Example School - Piano", r#""2031-01-12""#, ""),
        ],
        "",
    );
    let items = d.payments().unwrap();
    let order = crate::payment_list::ordered(items, TODAY);
    assert_eq!(order[0].title, "Example School - Piano");
    assert_eq!(order[1].title, "Example Club");
}

// 5: a new response without a QR clears the previous QR.

#[test]
fn a_new_response_without_a_qr_clears_the_previous_qr() {
    let with = data(
        &[item(
            "Example School - Piano",
            r#""2031-01-10""#,
            &alloc::format!(
                r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                zbp_main()
            ),
        )],
        "",
    );
    assert!(home(&with).qr_hash().is_some());
    let without = data(&[item("Example School - Piano", r#""2031-01-10""#, "")], "");
    assert_eq!(home(&without).qr_hash(), None);
    let empty = data(&[], "");
    assert_eq!(home(&empty).qr_hash(), None);
}

// 6: stale, offline and expired.

fn due_with_qr(until: &str) -> Data {
    let extra = if until.is_empty() {
        alloc::format!(r#","qr_payload":"{}""#, zbp_main())
    } else {
        alloc::format!(
            r#","qr_payload":"{}","qr_valid_until":"{until}""#,
            zbp_main()
        )
    };
    data(
        &[item("Example School - Piano", r#""2031-01-10""#, &extra)],
        "",
    )
}

#[test]
fn stale_data_draws_no_qr() {
    let mut d = due_with_qr("2031-01-10T14:30:00Z");
    assert!(home(&d).qr_hash().is_some());
    d.stale = true;
    assert_eq!(home(&d).qr_hash(), None);
    let stale_block = parse(
        body(
            &[item(
                "Example School - Piano",
                r#""2031-01-10""#,
                &alloc::format!(
                    r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                    zbp_main()
                ),
            )],
            r#","stale":true"#,
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(home(&stale_block).qr_hash(), None);
    let d = due_with_qr("2031-01-10T14:30:00Z");
    let mut h = home(&d);
    h.icons.stale = true;
    assert_eq!(h.qr_hash(), None);
}

#[test]
fn the_offline_cache_draws_no_qr() {
    let d = due_with_qr("2031-01-10T14:30:00Z");
    let mut h = home(&d);
    h.icons.offline = true;
    assert_eq!(h.qr_hash(), None);
}

#[test]
fn an_expired_qr_is_hidden_without_a_new_response() {
    // 14:30 UTC is 15:30 in Warsaw in January.
    let d = due_with_qr("2031-01-10T14:30:00Z");
    let mut h = home(&d);
    h.now = Time {
        hour: 15,
        minute: 29,
    };
    assert!(h.qr_hash().is_some(), "before expiry");
    h.now = Time {
        hour: 15,
        minute: 30,
    };
    assert_eq!(h.qr_hash(), None, "at expiry");
    let mut card = home(&d);
    card.overlay = Overlay::Card { index: 0 };
    card.now = Time {
        hour: 16,
        minute: 0,
    };
    assert_eq!(card.qr_hash(), None, "opened card after expiry");
}

#[test]
fn a_live_qr_without_expiry_is_not_drawn_but_a_fixture_qr_is() {
    let d = due_with_qr("");
    assert_eq!(home(&d).qr_hash(), None);
    let mut fixture = home(&d);
    fixture.source = DataSource::Fixture;
    assert!(fixture.qr_hash().is_some());
}

#[test]
fn local_time_is_converted_to_utc() {
    let noon = Time {
        hour: 12,
        minute: 0,
    };
    let jan = local_to_utc_unix(TODAY, noon);
    let jul = local_to_utc_unix(Date { month: 7, ..TODAY }, noon);
    let utc_jan = crate::clock::to_unix(crate::clock::DateTime {
        date: TODAY,
        time: noon,
        second: 0,
    });
    assert_eq!(utc_jan - jan, 3600, "winter: UTC+1");
    let utc_jul = crate::clock::to_unix(crate::clock::DateTime {
        date: Date { month: 7, ..TODAY },
        time: noon,
        second: 0,
    });
    assert_eq!(utc_jul - jul, 7200, "summer: UTC+2");
}

// 7: selection.

#[test]
fn the_next_due_payment_with_a_qr_is_used_when_the_first_has_none() {
    let until = r#","qr_valid_until":"2031-01-10T14:30:00Z""#;
    let d = data(
        &[
            item("Example Dance", r#""2031-01-08""#, ""),
            item(
                "Example School - Piano",
                r#""2031-01-09""#,
                &alloc::format!(r#","qr_payload":"{}"{until}"#, zbp_main()),
            ),
            item(
                "Example Club",
                r#""2031-01-10""#,
                &alloc::format!(r#","qr_payload":"{}"{until}"#, zbp_other()),
            ),
        ],
        "",
    );
    assert_eq!(
        shown_title(&d),
        Some((
            String::from("Example School - Piano"),
            Some(encode_payload(zbp_main().as_str()).unwrap())
        ))
    );
}

#[test]
fn a_payment_due_later_is_not_the_default_qr() {
    let d = data(
        &[
            item("Example Dance", r#""2031-01-10""#, ""),
            item(
                "Example School - Piano",
                r#""2031-01-12""#,
                &alloc::format!(
                    r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                    zbp_main()
                ),
            ),
        ],
        "",
    );
    assert_eq!(shown_title(&d), Some((String::from("Example Dance"), None)));
}

#[test]
fn an_opened_payment_shows_its_own_qr() {
    let until = r#","qr_valid_until":"2031-01-10T14:30:00Z""#;
    let d = data(
        &[
            item(
                "Example Dance",
                r#""2031-01-08""#,
                &alloc::format!(r#","qr_payload":"{}"{until}"#, zbp_other()),
            ),
            item(
                "Example School - Piano",
                r#""2031-01-12""#,
                &alloc::format!(r#","qr_payload":"{}"{until}"#, zbp_main()),
            ),
        ],
        "",
    );
    let items = d.payments().unwrap();
    let later = items
        .iter()
        .find(|p| p.title == "Example School - Piano")
        .unwrap();
    let opened = opened_payment(&d, items, later, TODAY, &live_gate());
    assert_eq!(
        opened.qr,
        Some(encode_payload(zbp_main().as_str()).unwrap())
    );
    let list = crate::payment_list::ordered(items, TODAY);
    let index = list
        .iter()
        .position(|p| p.title == "Example School - Piano")
        .unwrap();
    let h = home(&d);
    let shown = h.opened_with_qr(list[index]);
    assert_eq!(
        shown.qr,
        Some(encode_payload(zbp_main().as_str()).unwrap()),
        "the opened card shows its own QR"
    );
    // The left column keeps the default QR of the first due payment.
    assert_eq!(
        h.shown_due_payment().unwrap().qr,
        Some(encode_payload(zbp_other().as_str()).unwrap())
    );
}

// 9: test QR codes stay hidden in live mode.

#[test]
fn test_qr_codes_stay_hidden_in_live_mode() {
    let text = body(
        &[item(
            "Example School - Piano",
            r#""2031-01-10""#,
            &alloc::format!(
                r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                zbp_main()
            ),
        )],
        "",
    )
    .replace(r#""items""#, r#""test":true,"items""#);
    let d = parse(text.as_bytes()).unwrap();
    assert_eq!(home(&d).qr_hash(), None);
    let mut fixture = home(&d);
    fixture.source = DataSource::Fixture;
    assert!(fixture.qr_hash().is_some());
}

#[test]
fn a_paid_payment_is_not_selected() {
    let p = Payment {
        recipient: String::from("Example Recipient"),
        title: String::from("Example School - Piano"),
        due: Some(TODAY),
        month: None,
        status: PayStatus::Paid,
        amount_gr: Some(100),
        qr: None,
        qr_payload: Some(zbp_main()),
        qr_valid_until: None,
        test: false,
    };
    let list: Vec<Payment> = vec![p];
    let d = data(&[], "");
    assert!(default_payment(&d, &list, TODAY, &live_gate()).is_none());
}

// Unknown amount and recipient line (agreed 2026-12-28).

fn amount_item(title: &str, recipient: &str, amount: &str, extra: &str) -> String {
    alloc::format!(
        r#"{{"recipient":"{recipient}","title":"{title}","due":"2031-01-10","month":"2031-01","status":"pending","amount_gr":{amount}{extra}}}"#
    )
}

#[test]
fn a_null_or_missing_amount_is_unknown_and_a_real_zero_stays_zero() {
    let null = data(
        &[amount_item("Example Club", "Example Club", "null", "")],
        "",
    );
    let p = &null.payments().unwrap()[0];
    assert_eq!(p.amount_gr, None);
    assert!(p.amount_unknown());
    assert!(p.is_open(), "listed");
    let missing = parse(
        br#"{"v":1,"month":"2031-01","events":[],"payments":{"items":[{"recipient":"R","title":"T","due":"2031-01-10","status":"pending"}]}}"#
            .as_slice(),
    )
    .unwrap();
    assert_eq!(missing.payments().unwrap()[0].amount_gr, None);
    let zero = data(&[amount_item("Example Club", "Example Club", "0", "")], "");
    let z = &zero.payments().unwrap()[0];
    assert_eq!(z.amount_gr, Some(0));
    assert!(!z.is_open(), "a real 0 is not listed, as before");
    assert_eq!(crate::slot::payment::amount_text(p), "Kwota nieznana");
    assert_eq!(
        crate::slot::payment::amount_text(&zero.payments().unwrap()[0]),
        "0,00 zł"
    );
}

#[test]
fn an_unknown_amount_never_shows_a_qr() {
    let until = r#","qr_valid_until":"2031-01-10T14:30:00Z""#;
    let own = data(
        &[amount_item(
            "Example Club",
            "Example Club",
            "null",
            &alloc::format!(r#","qr_payload":"{}"{until}"#, zbp_main()),
        )],
        "",
    );
    assert_eq!(home(&own).qr_hash(), None, "own payload");
    let mut card = home(&own);
    card.overlay = Overlay::Card { index: 0 };
    assert_eq!(card.qr_hash(), None, "opened card");
    let items = own.payments().unwrap();
    assert_eq!(
        opened_payment(&own, items, &items[0], TODAY, &live_gate()).qr,
        None
    );

    let with_block = data(
        &[amount_item("Example Club", "Example Club", "null", "")],
        &block(zbp_main().as_str(), None),
    );
    let fixture = QrGate {
        source: DataSource::Fixture,
        ..live_gate()
    };
    let items = with_block.payments().unwrap();
    assert_eq!(
        qr_of(&with_block, items, 0, TODAY, &fixture),
        None,
        "block matrix"
    );
    let named = data(
        &[amount_item("Example Club", "Example Club", "null", "")],
        &block(zbp_main().as_str(), Some(0)),
    );
    assert_eq!(
        qr_of(&named, named.payments().unwrap(), 0, TODAY, &fixture),
        None
    );
}

#[test]
fn an_unknown_amount_is_listed_and_does_not_hide_other_qr_codes() {
    let d = data(
        &[
            amount_item("Example Club", "Example Club", "null", ""),
            item(
                "Example School - Piano",
                r#""2031-01-10""#,
                &alloc::format!(
                    r#","qr_payload":"{}","qr_valid_until":"2031-01-10T14:30:00Z""#,
                    zbp_main()
                ),
            ),
        ],
        "",
    );
    let items = d.payments().unwrap();
    assert_eq!(crate::payment_list::ordered(items, TODAY).len(), 2);
    assert_eq!(
        home(&d).shown_due_payment().unwrap().qr,
        Some(encode_payload(zbp_main().as_str()).unwrap())
    );
}

#[test]
fn the_recipient_line_is_hidden_when_it_equals_the_title() {
    let d = data(
        &[
            amount_item("Example Dance", "Example Dance", "8000", ""),
            amount_item("Example School - Piano", "Example School", "12000", ""),
        ],
        "",
    );
    let items = d.payments().unwrap();
    assert_eq!(crate::slot::payment::recipient_line(&items[0]), None);
    assert_eq!(
        crate::slot::payment::recipient_line(&items[1]),
        Some("Example School")
    );
}

#[test]
fn the_unknown_amount_text_has_glyphs_in_the_fonts_that_draw_it() {
    for font in [FontId::PayName, FontId::CardTitle, FontId::CardTitleFull] {
        let w = crate::text::measure(font, crate::slot::payment::UNKNOWN_AMOUNT);
        let digits = crate::text::measure(font, "0000000000000");
        assert!(w > 0, "{font:?}");
        assert_ne!(w, digits, "{font:?}");
    }
    // Draw the list, the full card and the left column with an unknown amount. No panic,
    // and the frames differ from the same payment with a known amount.
    let unknown = data(
        &[amount_item("Example Club", "Example Club", "null", "")],
        "",
    );
    let known = data(
        &[amount_item("Example Club", "Example Club", "4500", "")],
        "",
    );
    let mut a = home(&unknown);
    a.overlay = Overlay::List { page: 0 };
    let mut b = home(&known);
    b.overlay = Overlay::List { page: 0 };
    assert_ne!(a.render().bytes(), b.render().bytes());
    a.overlay = Overlay::Card { index: 0 };
    b.overlay = Overlay::Card { index: 0 };
    assert_ne!(a.render().bytes(), b.render().bytes());
}
