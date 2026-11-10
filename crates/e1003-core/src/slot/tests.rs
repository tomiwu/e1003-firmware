//! Tests of the slot priority and views. Invented data only.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use super::quote::{author_row, close_target};
use super::*;
use crate::text::{self, FontId};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn pay(day_offset: u8, status: PayStatus) -> Payment {
    Payment {
        recipient: "Szkoła Testowa".into(),
        title: "Obiady".into(),
        due: add_days(
            Date {
                year: 2031,
                month: 3,
                day: 1,
            },
            day_offset,
        ),
        status,
        amount_gr: 1000,
    }
}

fn quote(bio: bool) -> Quote {
    Quote {
        text: "Przykładowy cytat do testu.".into(),
        author: "Autor Testowy".into(),
        bio: bio.then(|| String::from("Wymyślona osoba do testów. Żyła krótko.")),
    }
}

fn view(payments: &[Payment], q: Option<&Quote>, weather: bool, state: SlotState) -> SlotView {
    slot_view(
        &SlotInput {
            today: TODAY,
            payments,
            quote: q,
            has_weather: weather,
        },
        state,
    )
}

/// Payments, quote, has weather, state, wanted view.
type Case<'a> = (&'a [Payment], Option<&'a Quote>, bool, SlotState, SlotView);

#[test]
fn priority_table() {
    let q = quote(true);
    let open = SlotState {
        weather_open: true,
        bio_open: false,
    };
    let bio = SlotState {
        weather_open: false,
        bio_open: true,
    };
    let none = SlotState::default();
    let due_today = [pay(9, PayStatus::Pending)];
    let overdue = [pay(2, PayStatus::Paid), pay(5, PayStatus::Pending)];
    let soon = [pay(12, PayStatus::Pending)];
    let day7 = [pay(16, PayStatus::Pending)];
    let day8 = [pay(17, PayStatus::Pending)];
    let skipped = [pay(9, PayStatus::Skipped), pay(11, PayStatus::Paid)];
    let cases: [Case<'_>; 14] = [
        (&due_today, Some(&q), true, open, SlotView::Weather),
        (&due_today, Some(&q), false, open, SlotView::PaymentCard(0)),
        (&due_today, Some(&q), true, none, SlotView::PaymentCard(0)),
        (&overdue, Some(&q), false, none, SlotView::PaymentCard(1)),
        (&soon, Some(&q), false, none, SlotView::PaymentPreview),
        (&day7, Some(&q), false, none, SlotView::PaymentPreview),
        (&day8, Some(&q), false, none, SlotView::Quote),
        (&skipped, Some(&q), false, none, SlotView::Quote),
        (&[], Some(&q), false, none, SlotView::Quote),
        (&[], Some(&q), false, bio, SlotView::Bio),
        (&[], Some(&quote(false)), false, bio, SlotView::Quote),
        (&[], None, false, bio, SlotView::Fallback),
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
fn hit_targets() {
    let q = quote(true);
    let (_, row_y) = author_row().centre();
    assert_eq!(
        hit(SlotView::Quote, Some(&q), 900, row_y),
        Some(SlotTarget::OpenBio)
    );
    assert_eq!(
        hit(SlotView::Quote, Some(&q), 1768, row_y),
        Some(SlotTarget::OpenBio)
    );
    assert_eq!(hit(SlotView::Quote, Some(&q), 900, 1000), None);
    assert_eq!(
        hit(SlotView::Quote, Some(&quote(false)), 900, row_y),
        None,
        "no bio, no target"
    );
    let (cx, cy) = close_target().centre();
    assert_eq!(
        hit(SlotView::Bio, Some(&q), cx, cy),
        Some(SlotTarget::CloseBio)
    );
    assert_eq!(hit(SlotView::Bio, Some(&q), 900, row_y), None);
    assert_eq!(hit(SlotView::Fallback, None, cx, cy), None);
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

#[test]
fn views_stay_inside_the_slot_and_draw_the_line() {
    let q = quote(true);
    for (v, q) in [
        (SlotView::Quote, Some(&q)),
        (SlotView::Bio, Some(&q)),
        (SlotView::Fallback, None),
    ] {
        let mut fb = FrameBuffer::new_boxed();
        let _ = fb.fill_solid(&Rect::new(0, 0, 1872, 1404).rectangle(), Gray4::new(9));
        draw_slot(&mut fb, v, q, TODAY);
        let (x0, y0, x1, y1) = ink_box(&fb, SLOT).unwrap();
        assert!(
            x0 >= SLOT.x + 16 && x1 < SLOT.x + SLOT.w - 16 && y0 >= SLOT.y && y1 < SLOT.y + SLOT.h,
            "{v:?}"
        );
        assert_eq!(fb.pixel(716, 884), Some(Gray4::BLACK), "line above");
        assert_eq!(
            fb.pixel(716, 883),
            Some(Gray4::new(9)),
            "above the line is not touched"
        );
    }
}

#[test]
fn info_icon_only_with_bio() {
    let info_area = Rect::new(1736, 1290, 70, 84);
    let mut with = FrameBuffer::new_boxed();
    draw_slot(&mut with, SlotView::Quote, Some(&quote(true)), TODAY);
    assert!(ink_box(&with, info_area).is_some());
    let mut without = FrameBuffer::new_boxed();
    draw_slot(&mut without, SlotView::Quote, Some(&quote(false)), TODAY);
    assert!(ink_box(&without, info_area).is_none());
}
