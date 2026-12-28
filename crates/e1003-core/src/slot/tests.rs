use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::payment;
use super::quote::author_cy;
use super::*;
use crate::contract::PayStatus;
use crate::layout::{self, Rect};
use crate::text::{self, FontId};

fn lower() -> Rect {
    layout::right_column_layout(0, false).lower
}

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn pay(day_offset: u8, status: PayStatus) -> Payment {
    Payment {
        recipient: "Szkoła Testowa".into(),
        title: "Obiady".into(),
        due: Some(add_days(
            Date {
                year: 2031,
                month: 3,
                day: 1,
            },
            day_offset,
        )),
        status,
        amount_gr: Some(1000),
        qr: Some(crate::qr::tests::matrix()),
        qr_payload: None,
        test: false,
        month: None,
        qr_valid_until: None,
    }
}

fn quote(bio: bool) -> Quote {
    Quote {
        text: "Przykładowy cytat do testu.".into(),
        author: "Autor Testowy".into(),
        bio: bio.then(|| String::from("Wymyślona osoba do testów. Żyła krótko.")),
    }
}

fn input<'a>(payments: &'a [Payment], q: Option<&'a Quote>) -> SlotInput<'a> {
    SlotInput {
        today: TODAY,
        payments,
        quote: q,
        has_weather: false,
        has_dress: false,
        hide_due_card: false,
        source: crate::contract::DataSource::Fixture,
        qr: QrSource::Own,
        rotation: None,
    }
}

fn view(payments: &[Payment], q: Option<&Quote>, weather: bool, state: SlotState) -> SlotView {
    slot_view(
        &SlotInput {
            today: TODAY,
            payments,
            quote: q,
            has_weather: weather,
            has_dress: false,
            hide_due_card: false,
            source: crate::contract::DataSource::Live,
            qr: QrSource::Own,
            rotation: None,
        },
        state,
    )
}

type Case<'a> = (&'a [Payment], Option<&'a Quote>, bool, SlotState, SlotView);

#[test]
fn priority_table() {
    let q = quote(true);
    let open = SlotState {
        lower: crate::slot::LowerWidgetView::Meteogram,
        step: None,
    };
    let none = SlotState::default();
    let due_today = [pay(9, PayStatus::Pending)];
    let overdue = [pay(2, PayStatus::Paid), pay(5, PayStatus::Pending)];
    let soon = [pay(12, PayStatus::Pending)];
    let day7 = [pay(16, PayStatus::Pending)];
    let day8 = [pay(17, PayStatus::Pending)];
    let skipped = [pay(9, PayStatus::Skipped), pay(11, PayStatus::Paid)];
    let cases: [Case<'_>; 13] = [
        (&due_today, Some(&q), true, open, SlotView::Weather),
        (&due_today, Some(&q), false, open, SlotView::PaymentCard(0)),
        (&due_today, Some(&q), true, none, SlotView::PaymentCard(0)),
        (&overdue, Some(&q), false, none, SlotView::PaymentCard(1)),
        (&soon, Some(&q), false, none, SlotView::PaymentPreview),
        (&day7, Some(&q), false, none, SlotView::PaymentPreview),
        (&day8, Some(&q), false, none, SlotView::Quote),
        (&skipped, Some(&q), false, none, SlotView::Quote),
        (&[], Some(&q), false, none, SlotView::Quote),
        (&[], Some(&quote(false)), false, none, SlotView::Quote),
        (&[], None, false, none, SlotView::Fallback),
        (&[], None, true, none, SlotView::Weather),
        (&[], Some(&q), true, none, SlotView::Quote),
    ];
    for (i, (p, q, w, s, want)) in cases.into_iter().enumerate() {
        assert_eq!(view(p, q, w, s), want, "case {i}");
    }
}

#[test]
fn add_days_rolls_months_and_years() {
    assert_eq!(
        add_days(
            Date {
                year: 2031,
                month: 2,
                day: 25
            },
            7
        ),
        Date {
            year: 2031,
            month: 3,
            day: 4
        }
    );
    assert_eq!(
        add_days(
            Date {
                year: 2032,
                month: 2,
                day: 25
            },
            7
        ),
        Date {
            year: 2032,
            month: 3,
            day: 3
        }
    );
    assert_eq!(
        add_days(
            Date {
                year: 2031,
                month: 12,
                day: 30
            },
            3
        ),
        Date {
            year: 2032,
            month: 1,
            day: 2
        }
    );
    assert_eq!(add_days(TODAY, 0), TODAY);
}

#[test]
fn wrap_fits_and_cuts() {
    let w = 400;
    let lines = wrap(
        FontId::Quote,
        "jeden dwa trzy cztery pięć sześć siedem osiem dziewięć dziesięć",
        w,
        3,
    );
    assert_eq!(lines.len(), 3);
    assert!(
        lines.iter().all(|l| text::measure(FontId::Quote, l) <= w),
        "{lines:?}"
    );
    assert!(lines.last().is_some_and(|l| l.ends_with('…')), "{lines:?}");
    assert_eq!(
        wrap(FontId::Quote, "krótki", w, 3),
        vec![String::from("krótki")]
    );
    assert_eq!(wrap(FontId::Quote, "", w, 3), Vec::<String>::new());
    let long = wrap(FontId::Quote, "Konstantynopolitańczykowianeczka", 200, 3);
    assert_eq!(long.len(), 1);
    assert!(
        long.iter()
            .all(|l| text::measure(FontId::Quote, l) <= 200 && l.ends_with('…'))
    );
}

#[test]
fn quote_and_meteogram_slot_taps_hit_nothing() {
    let row_y = author_cy(SLOT);
    assert_eq!(hit(SlotView::Quote, SLOT, 1768, row_y), None);
    assert_eq!(hit(SlotView::Quote, SLOT, 900, row_y), None);
    assert_eq!(hit(SlotView::Fallback, SLOT, 1768, row_y), None);
    let close = Rect::new(SLOT.x + SLOT.w - 88, SLOT.y, 88, 88);
    let (cx, cy) = close.centre();
    assert_eq!(hit(SlotView::Weather, SLOT, cx, cy), None);
}

fn ink_box(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> Option<(i32, i32, i32, i32)> {
    let mut b = None;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let px = fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?);
            if px.is_some_and(|p| p != Gray4::WHITE) {
                b = Some(
                    b.map_or((x, y, x, y), |(a, c, d, e): (i32, i32, i32, i32)| {
                        (a.min(x), c.min(y), d.max(x), e.max(y))
                    }),
                );
            }
        }
    }
    b
}

fn darkest_ink(fb: &FrameBuffer<alloc::boxed::Box<[u8]>>, area: Rect) -> u8 {
    let mut best = 15u8;
    for y in area.y..area.y + area.h {
        for x in area.x..area.x + area.w {
            let (Some(xu), Some(yu)) = (u16::try_from(x).ok(), u16::try_from(y).ok()) else {
                continue;
            };
            let Some(c) = fb.pixel(xu, yu) else {
                continue;
            };
            if c != Gray4::WHITE {
                best = best.min(c.luma());
            }
        }
    }
    best
}

#[test]
fn views_stay_inside_the_slot_and_draw_the_line() {
    let q = quote(true);
    for (v, q) in [(SlotView::Quote, Some(&q)), (SlotView::Fallback, None)] {
        let mut fb = FrameBuffer::new_boxed();
        let _ = fb.fill_solid(&Rect::new(0, 0, 1872, 1404).rectangle(), Gray4::new(9));
        draw_slot(&mut fb, v, &input(&[], q), 0, lower());
        let (x0, y0, x1, y1) = ink_box(&fb, SLOT).unwrap();
        assert!(
            x0 >= SLOT.x + 16 && x1 < SLOT.x + SLOT.w - 16 && y0 >= SLOT.y && y1 < SLOT.y + SLOT.h,
            "{v:?}"
        );
        let rule = u16::try_from(lower().y).unwrap();
        assert_eq!(fb.pixel(716, rule), Some(Gray4::BLACK), "line above");
        assert_eq!(
            fb.pixel(716, rule.saturating_sub(1)),
            Some(Gray4::new(9)),
            "above the line is not touched"
        );
    }
}

#[test]
fn quote_author_ink_is_black() {
    let mut fb = FrameBuffer::new_boxed();
    draw_slot(
        &mut fb,
        SlotView::Quote,
        &input(&[], Some(&quote(false))),
        0,
        lower(),
    );
    let cy = author_cy(SLOT);
    let band = Rect::new(SLOT.x + 16, cy - 22, SLOT.w - 32, 44);
    assert_eq!(
        darkest_ink(&fb, band),
        0,
        "author line must be black, not light grey"
    );
}

#[test]
fn quote_has_no_info_icon_with_or_without_bio() {
    let info_area = Rect::new(1736, 1290, 70, 84);
    for bio in [true, false] {
        let mut fb = FrameBuffer::new_boxed();
        draw_slot(
            &mut fb,
            SlotView::Quote,
            &input(&[], Some(&quote(bio))),
            0,
            lower(),
        );
        assert!(
            ink_box(&fb, info_area).is_none(),
            "quote must not draw Icon::Info (bio={bio})"
        );
    }
}

fn close_icon_pixels(content: Rect) -> Vec<(i32, i32)> {
    use crate::icons::{Icon, Style, draw};
    use embedded_graphics_core::geometry::Point;
    let mut fb = FrameBuffer::new_boxed();
    let origin = Point::new(content.x + content.w - 88 + 18, content.y + 18);
    let _ = draw(&mut fb, Icon::Close, origin, 52, Style::NORMAL);
    let corner = Rect::new(content.x + content.w - 88, content.y, 88, 88);
    (corner.y..corner.y + corner.h)
        .flat_map(|y| (corner.x..corner.x + corner.w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap())
                .is_some_and(|p| p != Gray4::WHITE)
        })
        .collect()
}

#[test]
fn meteogram_has_no_close_icon_in_the_slot() {
    use crate::contract::parse;
    use crate::meteogram::draw_meteogram;
    let body = br#"{"v":1,"month":"2031-03","events":[],
    "weather":{"now":{"temp":7,"icon":61},"hourly":[
    {"time":"10:00","temp":7,"precip":0.0,"icon":2},
    {"time":"11:00","temp":8,"precip":0.5,"icon":61}]}}"#;
    let data = parse(body).unwrap();
    let content = layout::slot_content_rect(lower());
    let mut fb = FrameBuffer::new_boxed();
    draw_slot(
        &mut fb,
        SlotView::Weather,
        &SlotInput {
            today: TODAY,
            payments: &[],
            quote: None,
            has_weather: true,
            has_dress: false,
            hide_due_card: false,
            source: crate::contract::DataSource::Live,
            qr: QrSource::Own,
            rotation: None,
        },
        0,
        lower(),
    );
    draw_meteogram(&mut fb, &data.weather_hourly, content);
    for (x, y) in close_icon_pixels(content) {
        assert_eq!(
            fb.pixel(u16::try_from(x).unwrap(), u16::try_from(y).unwrap()),
            Some(Gray4::WHITE),
            "meteogram must not draw Icon::Close at ({x},{y})"
        );
    }
}

fn without_qr(mut p: Payment) -> Payment {
    p.qr = None;
    p
}

fn card_fb(p: &[Payment], hold: u8) -> FrameBuffer<alloc::boxed::Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    draw_slot(
        &mut fb,
        SlotView::PaymentCard(0),
        &input(p, None),
        hold,
        lower(),
    );
    fb
}

#[test]
fn payment_states_pick_the_view() {
    let q = quote(false);
    let cases = [
        (pay(8, PayStatus::Pending), SlotView::PaymentCard(0)),
        (pay(9, PayStatus::Pending), SlotView::PaymentCard(0)),
        (pay(10, PayStatus::Pending), SlotView::PaymentPreview),
        (pay(8, PayStatus::Paid), SlotView::Quote),
        (pay(9, PayStatus::Paid), SlotView::Quote),
        (pay(8, PayStatus::Skipped), SlotView::Quote),
        (pay(10, PayStatus::Skipped), SlotView::Quote),
    ];
    for (p, want) in cases {
        let day = p.due.unwrap();
        let got = view(&[p], Some(&q), false, SlotState::default());
        assert_eq!(got, want, "{day:?}");
    }
}

#[test]
fn bad_or_missing_qr_shows_the_quote() {
    let q = quote(false);
    let due = without_qr(pay(9, PayStatus::Pending));
    assert_eq!(
        view(&[due], Some(&q), false, SlotState::default()),
        SlotView::Quote
    );
    let skip_first = [
        without_qr(pay(8, PayStatus::Pending)),
        pay(9, PayStatus::Pending),
    ];
    assert_eq!(
        view(&skip_first, Some(&q), false, SlotState::default()),
        SlotView::PaymentCard(1)
    );
}

#[test]
fn amounts_and_dates() {
    assert_eq!(format_amount(0), "0,00 zł");
    assert_eq!(format_amount(5), "0,05 zł");
    assert_eq!(format_amount(45_000), "450,00 zł");
    assert_eq!(format_amount(123_456), "1 234,56 zł");
    assert_eq!(format_amount(100_000_000), "1 000 000,00 zł");
}

fn due_pay(due: Date) -> Payment {
    Payment {
        due: Some(due),
        ..pay(0, PayStatus::Pending)
    }
}

#[test]
fn due_date_in_words() {
    assert_eq!(format_due(&due_pay(TODAY), TODAY), "dziś");
    assert_eq!(format_due(&due_pay(add_days(TODAY, 1)), TODAY), "jutro");
    let nov = Date {
        year: 2031,
        month: 11,
        day: 10,
    };
    assert_eq!(format_due(&due_pay(nov), TODAY), "10 lis");
    assert_eq!(format_due(&due_pay(add_days(TODAY, 2)), TODAY), "12 mar");
    assert_eq!(format_due(&pay(1, PayStatus::Pending), TODAY), "2 mar");
    let new_year = Date {
        year: 2031,
        month: 12,
        day: 31,
    };
    assert_eq!(
        format_due(&due_pay(add_days(new_year, 1)), new_year),
        "jutro"
    );
}

#[test]
fn due_month_names_are_short_and_drawable() {
    let nov = Date {
        year: 2031,
        month: 11,
        day: 10,
    };
    let months = (1..=12).map(|month| {
        let d = Date {
            month,
            day: 1,
            ..nov
        };
        format_due(&due_pay(d), TODAY)
    });
    let all: Vec<String> = months.collect();
    assert_eq!(
        all,
        [
            "1 sty", "1 lut", "1 mar", "1 kwi", "1 maj", "1 cze", "1 lip", "1 sie", "1 wrz",
            "1 paź", "1 lis", "1 gru"
        ]
    );
    let words = ["dziś", "jutro"].map(String::from);
    for word in all.iter().chain(&words) {
        for font in [FontId::PayDue, FontId::CardDate] {
            assert!(word.chars().all(|c| text::has_glyph(font, c)), "{word}");
        }
    }
}

fn amount(mut p: Payment, amount_gr: u64) -> Payment {
    p.amount_gr = Some(amount_gr);
    p
}

#[test]
fn zero_amount_and_paid_payments_do_not_count_for_the_slot() {
    let q = quote(false);
    let zero_due = [amount(pay(9, PayStatus::Pending), 0)];
    assert_eq!(
        view(&zero_due, Some(&q), false, SlotState::default()),
        SlotView::Quote,
        "a 0 PLN payment due today has no card"
    );
    let closed = [
        amount(pay(11, PayStatus::Pending), 0),
        pay(12, PayStatus::Paid),
    ];
    assert_eq!(
        view(&closed, Some(&q), false, SlotState::default()),
        SlotView::Quote,
        "no preview for 0 PLN and paid rows"
    );
    let mixed = [
        amount(pay(11, PayStatus::Pending), 0),
        amount(pay(5, PayStatus::Pending), 0),
        pay(12, PayStatus::Pending),
    ];
    let rows = payment::preview_rows(&mixed, TODAY);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.first().map(|p| p.amount_gr), Some(Some(1000)));
}

#[test]
fn card_targets() {
    let v = SlotView::PaymentCard(0);
    let (skip, paid) = payment::buttons(SLOT);
    assert_eq!(
        hit(v, SLOT, skip.centre().0, skip.centre().1),
        Some(SlotTarget::Skip)
    );
    assert_eq!(
        hit(v, SLOT, paid.centre().0, paid.centre().1),
        Some(SlotTarget::Paid)
    );
    assert_eq!(
        hit(
            v,
            SLOT,
            payment::qr_box(SLOT).centre().0,
            payment::qr_box(SLOT).centre().1
        ),
        None,
        "the code"
    );
    let qr = payment::qr_box(SLOT);
    let col = qr.x + qr.w + 28;
    assert_eq!(
        hit(v, SLOT, col + 20, qr.y + 80),
        Some(SlotTarget::OpenPayments)
    );
    assert_eq!(hit(v, SLOT, 100, 100), None);
    assert_eq!(
        hit(SlotView::PaymentPreview, SLOT, 900, 1100),
        Some(SlotTarget::OpenPayments)
    );
    assert_eq!(hit(SlotView::PaymentPreview, SLOT, 100, 100), None);
}

#[test]
fn card_shows_a_code_and_the_hold_progress() {
    let p = [pay(9, PayStatus::Pending)];
    let idle = card_fb(&p, 0);
    let half = card_fb(&p, 50);
    assert!(ink_box(&idle, payment::qr_box(SLOT)).is_some());
    assert_ne!(idle.bytes(), half.bytes());
    let late = card_fb(&[pay(8, PayStatus::Pending)], 0);
    assert_ne!(idle.bytes(), late.bytes(), "overdue has another icon");
    assert!(ink_box(&card_fb(&p, 200), SLOT).is_some());
}

#[test]
fn preview_lists_at_most_two_rows_and_counts_all() {
    let p = [
        pay(14, PayStatus::Pending),
        pay(11, PayStatus::Pending),
        pay(12, PayStatus::Pending),
        pay(13, PayStatus::Skipped),
        pay(15, PayStatus::Paid),
    ];
    let due: Vec<_> = super::payment::upcoming(&p, TODAY)
        .iter()
        .map(|x| x.due.unwrap().day)
        .collect();
    assert_eq!(due, [12, 13, 15]);
    let mut fb = FrameBuffer::new_boxed();
    draw_slot(
        &mut fb,
        SlotView::PaymentPreview,
        &input(&p, None),
        0,
        lower(),
    );
    let third_row = Rect::new(SLOT.x, SLOT.y + 72 + 2 * 104, SLOT.w, 104);
    assert!(ink_box(&fb, third_row).is_none());
    let second_row = Rect::new(SLOT.x, SLOT.y + 72 + 104, SLOT.w, 104);
    assert!(ink_box(&fb, second_row).is_some());
}
