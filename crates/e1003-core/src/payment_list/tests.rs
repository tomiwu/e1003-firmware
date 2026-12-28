use super::*;
use crate::contract::{DataSource, PayStatus};
use alloc::string::{String, ToString};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn date(month: u8, day: u8) -> Date {
    Date {
        year: 2031,
        month,
        day,
    }
}

fn pay(title: &str, due: Date, status: PayStatus) -> Payment {
    Payment {
        recipient: "Szkoła Testowa".to_string(),
        title: title.to_string(),
        due: Some(due),
        status,
        amount_gr: Some(1250),
        qr: None,
        qr_payload: None,
        test: false,
        month: None,
        qr_valid_until: None,
    }
}

fn titles(list: &[&Payment]) -> Vec<String> {
    list.iter().map(|p| p.title.clone()).collect()
}

#[test]
fn only_open_payments_are_listed() {
    let mut zero = pay("zero", date(3, 11), PayStatus::Pending);
    zero.amount_gr = Some(0);
    let all = [
        zero,
        pay("paid", date(3, 8), PayStatus::Paid),
        pay("open", date(3, 12), PayStatus::Pending),
        pay("skipped", date(3, 11), PayStatus::Skipped),
    ];
    assert_eq!(titles(&ordered(&all, TODAY)), ["open"]);
    assert_eq!(row_hit(&all, TODAY, 0, 900, 226 + 60), Some(0));
    assert_eq!(row_hit(&all, TODAY, 0, 900, 226 + 132 + 60), None);
}

#[test]
fn order_is_overdue_then_pending_by_due_date() {
    let all = [
        pay("paid-new", date(3, 8), PayStatus::Paid),
        pay("pending-late", date(3, 20), PayStatus::Pending),
        pay("skipped", date(3, 11), PayStatus::Skipped),
        pay("overdue-new", date(3, 9), PayStatus::Pending),
        pay("paid-old", date(1, 1), PayStatus::Paid),
        pay("overdue-old", date(3, 1), PayStatus::Pending),
        pay("pending-soon", date(3, 12), PayStatus::Pending),
        pay("paid-older", date(2, 20), PayStatus::Paid),
    ];
    assert_eq!(
        titles(&ordered(&all, TODAY)),
        ["overdue-old", "overdue-new", "pending-soon", "pending-late",]
    );
}

#[test]
fn pages_hold_seven_rows() {
    let eight: Vec<Payment> = (1..=8)
        .map(|d| pay("p", date(3, 10 + d), PayStatus::Pending))
        .collect();
    assert_eq!(pages(&eight, TODAY), 2);
    assert_eq!(pages(&eight[..7], TODAY), 1);
    assert_eq!(pages(&[], TODAY), 1);
}

#[test]
fn row_hit_finds_pending_rows_only() {
    let all = [
        pay("a", date(3, 9), PayStatus::Pending),
        pay("b", date(3, 8), PayStatus::Paid),
    ];
    assert_eq!(row_hit(&all, TODAY, 0, 900, 226 + 60), Some(0));
    assert_eq!(row_hit(&all, TODAY, 0, 900, 226 + 132 + 60), None);
    assert_eq!(row_hit(&all, TODAY, 0, 900, 226 + 264 + 60), None);
    assert_eq!(row_hit(&all, TODAY, 0, 900, 100), None);
    assert_eq!(row_hit(&all, TODAY, 0, 900, 1300), None);
}

fn painted(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> usize {
    let mut n = 0;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let on = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            n += usize::from(on != Some(Gray4::WHITE));
        }
    }
    n
}

#[test]
fn list_draws_header_rows_and_pager_inside_the_area() {
    let mut fb = FrameBuffer::new_boxed();
    let all = [
        pay("Obiady", date(3, 9), PayStatus::Pending),
        pay("Wycieczka", date(3, 12), PayStatus::Pending),
        pay("Zeszyty", date(3, 8), PayStatus::Paid),
    ];
    draw_list(&mut fb, &all, TODAY, 5);
    assert!(painted(&fb, Rect::new(AREA.x, AREA.y, AREA.w, HEADER_H)) > 0);
    assert!(painted(&fb, Rect::new(AREA.x, 226, AREA.w, ROW_H * 3)) > 0);
    assert_eq!(
        painted(&fb, Rect::new(AREA.x, 226 + ROW_H * 3, AREA.w, ROW_H * 4)),
        0
    );
    assert!(painted(&fb, PAGER) > 0);
    assert_eq!(painted(&fb, Rect::new(0, 0, AREA.x, 1404)), 0);
}

#[test]
fn pager_hit_goes_back_on_the_left_and_forward_on_the_right() {
    let y = PAGER.y + 10;
    let left = PAGER.x + 10;
    let right = PAGER.x + PAGER.w - 10;
    assert_eq!(pager_hit(0, 1, right, y), None, "one page: no buttons");
    assert_eq!(pager_hit(0, 3, left, y), None, "first page has no back");
    assert_eq!(pager_hit(0, 3, right, y), Some(1));
    assert_eq!(pager_hit(1, 3, left, y), Some(0));
    assert_eq!(pager_hit(2, 3, right, y), None, "last page has no forward");
    assert_eq!(pager_hit(1, 3, right, PAGER.y - 1), None, "above the band");
}

#[test]
fn second_page_shows_the_previous_button() {
    let many: Vec<Payment> = (1..=8)
        .map(|d| pay("p", date(3, 10 + d), PayStatus::Pending))
        .collect();
    let mut fb = FrameBuffer::new_boxed();
    draw_list(&mut fb, &many, TODAY, 1);
    let prev = Rect::new(PAGER.x + l::MARGIN, PAGER.y + 16, TARGET, TARGET);
    assert!(painted(&fb, prev) > 0);
}

#[test]
fn full_card_draws_text_and_both_buttons() {
    let mut fb = FrameBuffer::new_boxed();
    draw_full_card(
        &mut fb,
        &pay("Obiady", date(3, 9), PayStatus::Pending),
        TODAY,
        0,
        DataSource::Live,
    );
    assert!(painted(&fb, SKIP) > 0);
    assert!(painted(&fb, PAID) > 0);
    assert!(painted(&fb, Rect::new(COL_X, QR_BOX.y + 20, COL_W, 300)) > 0);
}

fn test_pay(title: &str) -> Payment {
    let mut p = pay(title, date(3, 12), PayStatus::Pending);
    p.qr_payload = Some(String::from(crate::qr::tests::PAYLOAD));
    p.test = true;
    p
}

fn header_tag() -> Rect {
    crate::test_tag::tag_at(
        BACK.x + BACK.w + GAP + i32::from(CARD_W) + GAP,
        BACK.centre().1,
    )
}

fn black(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> usize {
    let mut n = 0;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let on = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            n += usize::from(on == Some(Gray4::BLACK));
        }
    }
    n
}

#[test]
fn test_data_draws_the_tag_in_the_list_header() {
    let tag = header_tag();
    assert!(
        tag.y >= AREA.y && tag.y + tag.h <= AREA.y + HEADER_H - 4,
        "not cut"
    );
    let mut fb = FrameBuffer::new_boxed();
    draw_list(&mut fb, &[test_pay("Obiady")], TODAY, 0);
    assert!(black(&fb, tag) * 2 > usize::try_from(tag.w * tag.h).unwrap());
    let mut live = FrameBuffer::new_boxed();
    draw_list(
        &mut live,
        &[pay("Obiady", date(3, 12), PayStatus::Pending)],
        TODAY,
        0,
    );
    assert_eq!(painted(&live, tag), 0);
}

#[test]
fn test_data_in_live_mode_draws_the_tag_and_no_qr_modules() {
    let p = test_pay("Obiady");
    let mut fb = FrameBuffer::new_boxed();
    draw_full_card(&mut fb, &p, TODAY, 0, DataSource::Live);
    assert_eq!(black(&fb, QR_BOX), 0, "no QR in live mode");
    assert!(black(&fb, header_tag()) > 0);
    let mut fixture = FrameBuffer::new_boxed();
    draw_full_card(&mut fixture, &p, TODAY, 0, DataSource::Fixture);
    assert!(black(&fixture, QR_BOX) > 0, "fixture shows the QR");
    assert!(black(&fixture, header_tag()) > 0);
}

#[test]
fn full_card_encodes_the_qr_from_the_payload() {
    let mut p = test_pay("Obiady");
    p.test = false;
    let mut fb = FrameBuffer::new_boxed();
    draw_full_card(&mut fb, &p, TODAY, 0, DataSource::Live);
    assert!(black(&fb, QR_BOX) > 0);
}

fn gray_in(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> usize {
    let mut n = 0;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let on = fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            n += usize::from(on.is_some_and(|c| c != Gray4::WHITE));
        }
    }
    n
}

#[test]
fn card_without_a_qr_shows_a_grey_fallback_and_no_black() {
    let mut fb = FrameBuffer::new_boxed();
    draw_full_card(
        &mut fb,
        &pay("Obiady", date(3, 9), PayStatus::Pending),
        TODAY,
        0,
        DataSource::Live,
    );
    assert_eq!(black(&fb, QR_BOX), 0, "nothing that a phone could read");
    let frame_top = Rect::new(QR_BOX.x, QR_BOX.y, QR_BOX.w, NO_QR_BORDER);
    assert_eq!(
        gray_in(&fb, frame_top),
        usize::try_from(QR_BOX.w * NO_QR_BORDER).unwrap()
    );
    let inside = Rect::new(QR_BOX.x + 40, QR_BOX.y + 200, QR_BOX.w - 80, 140);
    assert!(gray_in(&fb, inside) > 0, "the text is drawn");
}

#[test]
fn card_with_a_qr_has_no_fallback_frame() {
    let mut p = pay("Obiady", date(3, 9), PayStatus::Pending);
    p.qr = Some(crate::qr::tests::matrix());
    let mut fb = FrameBuffer::new_boxed();
    draw_full_card(&mut fb, &p, TODAY, 0, DataSource::Live);
    assert!(black(&fb, QR_BOX) > 0);
    let inside = Rect::new(QR_BOX.x + 40, QR_BOX.y + 200, QR_BOX.w - 80, 140);
    let mut plain = FrameBuffer::new_boxed();
    draw_full_card(
        &mut plain,
        &pay("Obiady", date(3, 9), PayStatus::Pending),
        TODAY,
        0,
        DataSource::Live,
    );
    assert_ne!(gray_in(&fb, inside), gray_in(&plain, inside));
}

/// Width that the name gets in a row, and the name as it is drawn there.
fn row_name(p: &Payment, g: &crate::slot::payment::RowGeom, row_h: i32) -> (i32, String) {
    let bar = crate::overdue_label::reserve(p.is_overdue(TODAY));
    let layout = crate::slot::payment::row_layout(p, TODAY, g, bar, row_h);
    let width = layout.name_width(g, bar);
    let drawn = text::fit_ellipsis(FontId::PayName, &p.title, u32::try_from(width).unwrap_or(0));
    (width, drawn)
}

fn list_geom() -> crate::slot::payment::RowGeom {
    let amount_right = AREA.x + AREA.w - ROW_MARGIN - TARGET - GAP;
    crate::slot::payment::RowGeom {
        name_x: AREA.x + ROW_MARGIN + i32::from(STATUS_ICON) + GAP,
        amount_right,
        fixed_due_x: amount_right - AMOUNT_W - DUE_W,
        gap: GAP,
    }
}

fn slot_geom(events: usize) -> crate::slot::payment::RowGeom {
    let area =
        crate::layout::slot_content_rect(crate::layout::right_column_layout(events, false).lower);
    let right = area.x + area.w - crate::layout::MARGIN;
    crate::slot::payment::RowGeom {
        name_x: area.x + crate::layout::MARGIN + 48 + 20,
        amount_right: right,
        fixed_due_x: right - 250 - 150,
        gap: 20,
    }
}

/// The worst case: no due date, a month, and an unknown amount. The drawn name keeps at
/// least about 10 characters in the payment list and in the slot preview.
#[test]
fn the_name_keeps_ten_characters_in_the_worst_case_row() {
    let mut p = pay(
        "Example School - Piano and more lessons",
        date(3, 12),
        PayStatus::Pending,
    );
    p.due = None;
    p.month = Some(crate::contract::Month {
        year: 2031,
        month: 1,
    });
    p.amount_gr = None;
    let ten = i32::try_from(text::measure(FontId::PayName, "nnnnnnnnnn")).unwrap_or(0);
    let ellipsis = i32::try_from(text::measure(FontId::PayName, "…")).unwrap_or(0);
    let cases = [
        ("list", list_geom(), ROW_H),
        ("slot", slot_geom(0), 104),
        ("dense slot", slot_geom(9), 104),
    ];
    for (name, g, row_h) in cases {
        let (width, drawn) = row_name(&p, &g, row_h);
        assert!(
            width >= ten + ellipsis,
            "{name}: name width {width} is below {ten} + ellipsis {ellipsis}, drawn {drawn}"
        );
        let prefix = drawn.trim_end_matches('…');
        assert!(
            prefix.chars().count() >= 10,
            "{name}: drawn name {drawn} shows fewer than 10 characters"
        );
    }
}

/// In the slot preview the row is too short for two lines. The worst case still keeps the
/// full texts, because the slot row is wide enough. A narrower row uses the shorter texts.
#[test]
fn the_slot_preview_worst_case_uses_the_short_due_text() {
    let mut p = pay("Example School - Piano", date(3, 12), PayStatus::Pending);
    p.due = None;
    p.month = Some(crate::contract::Month {
        year: 2031,
        month: 1,
    });
    p.amount_gr = None;
    let g = slot_geom(0);
    let layout = crate::slot::payment::row_layout(&p, TODAY, &g, 0, 104);
    match layout {
        crate::slot::payment::RowLayout::OneLine(t) => {
            assert_eq!(t.due, "Brak terminu 01.2031");
            assert_eq!(t.amount, "Kwota nieznana");
        }
        crate::slot::payment::RowLayout::TwoLines { .. } => panic!("expected one line"),
    }
    // A narrower row drops the month from the due text.
    let narrow = crate::slot::payment::RowGeom {
        name_x: g.name_x + 150,
        ..g
    };
    let t = crate::slot::payment::narrow_row_texts(&p, TODAY, &narrow, 0);
    assert_eq!(t.due, "Brak terminu");
    assert_eq!(t.amount, "Kwota nieznana");
    // A still narrower row also shortens the unknown amount.
    let narrow = crate::slot::payment::RowGeom {
        name_x: g.name_x + 300,
        ..g
    };
    let t = crate::slot::payment::narrow_row_texts(&p, TODAY, &narrow, 0);
    assert_eq!(t.due, "Brak terminu");
    assert_eq!(t.amount, crate::slot::payment::SHORT_UNKNOWN_AMOUNT);
    // A row with room for the full texts keeps them.
    let mut known = p.clone();
    known.amount_gr = Some(4500);
    let layout = crate::slot::payment::row_layout(&known, TODAY, &g, 0, 104);
    match layout {
        crate::slot::payment::RowLayout::OneLine(t) => assert_eq!(t.due, "Brak terminu 01.2031"),
        crate::slot::payment::RowLayout::TwoLines { .. } => panic!("expected one line"),
    }
}

/// A recipient of 60 characters (the server limit). Invented text.
const RECIPIENT_60: &str = "Example Recipient Organisation For Children Activities 12345";

fn body_with_recipient(recipient: &str) -> String {
    alloc::format!(
        r#"{{"v":1,"month":"2031-01","events":[],"payments":{{"stale":false,"items":[{{"recipient":"{recipient}","title":"Example School - Piano","due":"2031-01-10","month":"2031-01","status":"pending","amount_gr":12000,"child":"M"}}]}}}}"#
    )
}

fn pixels_of_recipient(
    recipient: &str,
    draw: impl Fn(&mut crate::framebuffer::FrameBuffer<alloc::boxed::Box<[u8]>>, &Payment),
) -> alloc::vec::Vec<(i32, i32)> {
    let data = crate::contract::parse(body_with_recipient(recipient).as_bytes()).unwrap();
    let items = data.payments().unwrap();
    assert_eq!(items[0].recipient, recipient, "the full recipient is kept");
    assert!(!items[0].test, "missing payments.test is false");
    let mut with = crate::framebuffer::FrameBuffer::new_boxed();
    draw(&mut with, &items[0]);
    // The same card without the recipient line (recipient equals the title).
    let data =
        crate::contract::parse(body_with_recipient("Example School - Piano").as_bytes()).unwrap();
    let mut without = crate::framebuffer::FrameBuffer::new_boxed();
    draw(&mut without, &data.payments().unwrap()[0]);
    let mut diff = alloc::vec::Vec::new();
    for y in 0..crate::framebuffer::HEIGHT {
        for x in 0..crate::framebuffer::WIDTH {
            if with.pixel(x, y) != without.pixel(x, y) {
                diff.push((i32::from(x), i32::from(y)));
            }
        }
    }
    diff
}

fn inside(r: Rect, x: i32, y: i32) -> bool {
    (r.x..r.x + r.w).contains(&x) && (r.y..r.y + r.h).contains(&y)
}

type Fb = crate::framebuffer::FrameBuffer<alloc::boxed::Box<[u8]>>;

fn draw_slot_card(fb: &mut Fb, p: &Payment, events: usize, source: DataSource) {
    let lower = crate::layout::right_column_layout(events, false).lower;
    let input = crate::slot::SlotInput {
        today: date(1, 10),
        payments: core::slice::from_ref(p),
        quote: None,
        has_weather: false,
        has_dress: false,
        hide_due_card: false,
        source,
        qr: crate::slot::QrSource::Own,
        rotation: None,
    };
    crate::slot::draw_slot(fb, crate::slot::SlotView::PaymentCard(0), &input, 0, lower);
}

/// The recipient pixels of the slot card stay in the slot and do not touch the buttons.
fn check_slot_recipient(recipient: &str, events: usize, source: DataSource) {
    let lower = crate::layout::right_column_layout(events, false).lower;
    let content = crate::layout::slot_content_rect(lower);
    let diff = pixels_of_recipient(recipient, |fb, p| draw_slot_card(fb, p, events, source));
    assert!(!diff.is_empty(), "the recipient line is drawn");
    let (skip, paid) = crate::slot::payment::buttons(content);
    for (x, y) in diff {
        assert!(
            inside(content, x, y),
            "slot {events}: ({x},{y}) outside the slot"
        );
        let on_button = inside(skip, x, y) || inside(paid, x, y);
        assert!(
            !(on_button && source == DataSource::Fixture),
            "slot {events}: recipient ({x},{y}) touches a button"
        );
    }
}

/// The recipient pixels of the full card stay in the column and do not touch the buttons.
fn check_full_recipient(recipient: &str, source: DataSource) {
    let diff = pixels_of_recipient(recipient, |fb, p| {
        draw_full_card_with(fb, p, date(1, 10), 0, source, source == DataSource::Fixture);
    });
    assert!(!diff.is_empty(), "the recipient line is drawn");
    for (x, y) in diff {
        assert!(
            (COL_X..COL_X + COL_W).contains(&x),
            "full card: ({x},{y}) outside the column"
        );
        let on_button = inside(SKIP, x, y) || inside(PAID, x, y);
        assert!(
            !(on_button && source == DataSource::Fixture),
            "full card: recipient ({x},{y}) touches a button"
        );
    }
}

/// A recipient of 60 characters stays in its column and does not touch the buttons,
/// on the slot card (normal and dense, fixture and live) and on the full card.
/// The body has no `payments.test`, as the live source sends it.
#[test]
fn a_recipient_of_60_characters_renders_without_overflow() {
    assert_eq!(RECIPIENT_60.chars().count(), 60);
    let wide = "W".repeat(60);
    for recipient in [RECIPIENT_60, wide.as_str()] {
        for events in [0, 9] {
            for source in [DataSource::Fixture, DataSource::Live] {
                check_slot_recipient(recipient, events, source);
            }
        }
        for source in [DataSource::Fixture, DataSource::Live] {
            check_full_recipient(recipient, source);
        }
    }
}
