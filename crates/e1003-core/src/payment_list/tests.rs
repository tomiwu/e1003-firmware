use super::*;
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
        due,
        status,
        amount_gr: 1250,
        qr: None,
        qr_payload: None,
    }
}

fn titles(list: &[&Payment]) -> Vec<String> {
    list.iter().map(|p| p.title.clone()).collect()
}

#[test]
fn order_is_overdue_pending_then_recent_paid_and_skips_the_rest() {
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
        [
            "overdue-old",
            "overdue-new",
            "pending-soon",
            "pending-late",
            "paid-new",
            "paid-older"
        ]
    );
}

#[test]
fn day_number_counts_days_over_month_and_year_ends() {
    let end = Date {
        year: 2030,
        month: 12,
        day: 31,
    };
    assert_eq!(day_number(date(1, 1)) - day_number(end), 1);
    assert_eq!(day_number(date(3, 1)) - day_number(date(2, 28)), 1);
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
    );
    assert!(painted(&fb, SKIP) > 0);
    assert!(painted(&fb, PAID) > 0);
    assert!(painted(&fb, Rect::new(COL_X, QR_BOX.y + 20, COL_W, 300)) > 0);
}
