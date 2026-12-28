use super::LowerWidgetView::{Clothes, Meteogram};
use super::*;
use crate::contract::{InfoSlotSchedule, PayStatus};
use crate::refresh_policy::LocalTime;

const MONDAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};
const SATURDAY: Date = Date {
    year: 2031,
    month: 3,
    day: 15,
};

fn quote() -> Quote {
    Quote {
        text: "Invented quote.".into(),
        author: "Invented Author".into(),
        bio: None,
    }
}

fn pay(due: Date) -> Payment {
    Payment {
        recipient: "Invented School".into(),
        title: "Invented lunch".into(),
        due: Some(due),
        status: PayStatus::Pending,
        amount_gr: Some(1000),
        qr: Some(crate::qr::tests::matrix()),
        qr_payload: None,
        test: false,
        month: None,
        qr_valid_until: None,
    }
}

fn input<'a>(
    schedule: &'a InfoSlotSchedule,
    (day, hour, minute): (Date, u8, u8),
    payments: &'a [Payment],
    q: Option<&'a Quote>,
) -> SlotInput<'a> {
    let now = LocalTime {
        date: day,
        hour,
        minute,
    };
    SlotInput {
        today: day,
        payments,
        quote: q,
        has_weather: true,
        has_dress: true,
        hide_due_card: false,
        source: crate::contract::DataSource::Live,
        qr: QrSource::Own,
        rotation: rotation_step(now, schedule),
    }
}

fn shown(input: &SlotInput<'_>) -> SlotView {
    slot_view(input, SlotState::default())
}

#[test]
fn the_window_rotates_quote_clothes_and_meteogram() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    for (hour, minute, want) in [
        (6, 30, SlotView::Quote),
        (6, 45, SlotView::Clothes),
        (7, 0, SlotView::Weather),
        (7, 15, SlotView::Quote),
    ] {
        let i = input(&s, (MONDAY, hour, minute), &[], Some(&q));
        assert_eq!(shown(&i), want, "{hour}:{minute}");
    }
}

#[test]
fn a_due_payment_with_a_qr_wins_over_the_rotation() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    let due = [pay(MONDAY)];
    let i = input(&s, (MONDAY, 6, 30), &due, Some(&q));
    assert_eq!(shown(&i), SlotView::PaymentCard(0));
    let i = input(&s, (MONDAY, 7, 0), &due, Some(&q));
    assert_eq!(shown(&i), SlotView::PaymentCard(0));
}

#[test]
fn the_seven_day_preview_does_not_replace_the_rotation() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    let soon = [pay(add_days(MONDAY, 3))];
    let i = input(&s, (MONDAY, 6, 30), &soon, Some(&q));
    assert_eq!(shown(&i), SlotView::Quote);
    let i = input(&s, (MONDAY, 8, 30), &soon, Some(&q));
    assert_eq!(shown(&i), SlotView::PaymentPreview, "after the window");
}

#[test]
fn a_widget_without_data_is_skipped_in_window_order() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    let no_dress = SlotInput {
        has_dress: false,
        ..input(&s, (MONDAY, 6, 45), &[], Some(&q))
    };
    assert_eq!(shown(&no_dress), SlotView::Weather);
    let no_weather = SlotInput {
        has_weather: false,
        ..input(&s, (MONDAY, 7, 0), &[], Some(&q))
    };
    assert_eq!(shown(&no_weather), SlotView::Quote, "wraps to the start");
    let no_quote = input(&s, (MONDAY, 6, 30), &[], None);
    assert_eq!(shown(&no_quote), SlotView::Clothes);
    let nothing = SlotInput {
        has_dress: false,
        has_weather: false,
        ..input(&s, (MONDAY, 6, 30), &[], None)
    };
    assert_eq!(shown(&nothing), SlotView::Fallback);
}

#[test]
fn outside_the_window_the_normal_rules_apply() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    for at in [(SATURDAY, 7, 0), (MONDAY, 8, 30)] {
        let i = input(&s, at, &[], Some(&q));
        assert_eq!(i.rotation, None);
        assert_eq!(shown(&i), SlotView::Quote);
    }
}

#[test]
fn a_tap_holds_until_the_next_step() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    let at_0650 = input(&s, (MONDAY, 6, 50), &[], Some(&q));
    let step = at_0650.rotation.map(|r| r.start);
    let tapped = SlotState {
        lower: Meteogram,
        step,
    };
    assert_eq!(slot_view(&at_0650, tapped), SlotView::Weather);
    let at_0715 = input(&s, (MONDAY, 7, 15), &[], Some(&q));
    assert_eq!(
        slot_view(&at_0715, tapped),
        SlotView::Quote,
        "schedule again"
    );
    let quote_tap = SlotState {
        lower: LowerWidgetView::Quote,
        step,
    };
    assert_eq!(slot_view(&at_0650, quote_tap), SlotView::Quote);
    let due = [pay(MONDAY)];
    let with_due = SlotInput {
        payments: &due,
        ..at_0650
    };
    assert_eq!(slot_view(&with_due, quote_tap), SlotView::PaymentCard(0));
    assert_eq!(
        slot_view(&with_due, tapped),
        SlotView::Weather,
        "a tap opens it"
    );
}

#[test]
fn a_tap_from_the_window_ends_with_the_window() {
    let s = InfoSlotSchedule::default();
    let q = quote();
    let tapped = SlotState {
        lower: Clothes,
        step: input(&s, (MONDAY, 8, 20), &[], Some(&q))
            .rotation
            .map(|r| r.start),
    };
    let after = input(&s, (MONDAY, 8, 30), &[], Some(&q));
    assert_eq!(slot_view(&after, tapped), SlotView::Quote);
    let normal = SlotState {
        lower: Clothes,
        step: None,
    };
    assert_eq!(
        slot_view(&after, normal),
        SlotView::Clothes,
        "normal tap holds"
    );
}

fn home(data: &crate::contract::Data, hour: u8, minute: u8) -> crate::home::Home<'_> {
    crate::home::Home {
        data,
        today: MONDAY,
        now: crate::contract::Time { hour, minute },
        month: MONDAY.month(),
        selected: MONDAY,
        slot: SlotState::default(),
        overlay: crate::payment_list::Overlay::None,
        hold: 0,
        icons: crate::status::StatusIcons::default(),
        battery: None,
        dot: false,
        source: crate::contract::DataSource::Live,
    }
}

fn tap(h: &mut crate::home::Home<'_>, chip: Rect) -> bool {
    let (x, y) = chip.centre();
    h.tap(crate::input::Point { x, y }).is_some()
}

#[test]
fn home_taps_start_from_the_shown_widget_and_hold_for_the_step() {
    let body = include_bytes!("../../tests/fixtures/valid/dress-four.json");
    let data = crate::contract::parse(body).unwrap();
    let mut h = home(&data, 6, 45);
    assert_eq!(h.view(), SlotView::Clothes);
    assert_eq!(h.lower_view(), Clothes);
    assert!(!tap(&mut h, layout::WEATHER_BUTTON), "clothes already show");
    assert!(tap(&mut h, layout::QUOTE_CHIP));
    assert_eq!(h.view(), SlotView::Quote);
    assert_eq!(h.lower_view(), LowerWidgetView::Quote);
    h.now.minute = 59;
    assert_eq!(h.view(), SlotView::Quote, "same step");
    h.now = crate::contract::Time { hour: 7, minute: 0 };
    assert_eq!(h.view(), SlotView::Weather, "next step");
    assert_eq!(h.lower_view(), Meteogram);
}

#[test]
fn a_rotated_meteogram_opens_the_normal_split_on_a_dense_day() {
    let body = include_bytes!("../../../e1003-sim/fixtures/dense-day.json");
    let data = crate::contract::parse(body).unwrap();
    let split = |hour, minute| home(&data, hour, minute).right_column_layout().split;
    assert_eq!(split(6, 30), layout::RightColumnSplit::Dense);
    assert_eq!(split(7, 0), layout::RightColumnSplit::Normal);
}

/// The device fixtures of issue 330 at the fixture clock (Monday 10:30).
#[test]
fn rotation_fixtures_at_the_fixture_clock() {
    let body = include_bytes!("../../../e1003-sim/fixtures/rotation-home.json");
    let data = crate::contract::parse(body).unwrap();
    let h = home(&data, 10, 30);
    assert_eq!(h.view(), SlotView::Clothes);
    assert_eq!(home(&data, 10, 31).view(), SlotView::Weather);
    assert_eq!(
        home(&data, 11, 0).view(),
        SlotView::Quote,
        "after the window"
    );
    let body = include_bytes!("../../../e1003-sim/fixtures/rotation-payment-due.json");
    let data = crate::contract::parse(body).unwrap();
    let h = home(&data, 10, 30);
    assert!(
        h.due_payment().is_some(),
        "the due card shows in the left column"
    );
    assert_eq!(h.view(), SlotView::Clothes);
}
