use super::*;
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::Gray4;
use embedded_graphics_core::pixelcolor::GrayColor;
use embedded_graphics_core::primitives::Rectangle;

/// A new empty directory under the system temp dir for one test.
fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("e1003-sim-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn dot(fb: &mut FrameBuffer<Box<[u8]>>, x: i32, y: i32, level: u8) {
    fb.draw_iter([Pixel(Point::new(x, y), Gray4::new(level))])
        .unwrap();
}

#[test]
fn levels_map_to_full_range() {
    assert_eq!(gray4_to_gray8(0), 0);
    assert_eq!(gray4_to_gray8(8), 136);
    assert_eq!(gray4_to_gray8(15), 255);
}

#[test]
fn high_levels_are_clamped() {
    assert_eq!(gray4_to_gray8(16), 255);
    assert_eq!(gray4_to_gray8(u8::MAX), 255);
}

#[test]
fn render_png_is_an_8_bit_grey_png_of_the_frame() {
    let mut fb = FrameBuffer::new_boxed();
    dot(&mut fb, 0, 0, 0);
    dot(&mut fb, 1, 0, 1);
    let png = render_png(&fb);
    let img = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap();
    assert_eq!(img.color(), image::ColorType::L8);
    let img = img.into_luma8();
    assert_eq!(img.dimensions(), (1872, 1404));
    assert_eq!(img.get_pixel(0, 0).0, [0]);
    assert_eq!(img.get_pixel(1, 0).0, [17]);
    assert_eq!(img.get_pixel(2, 0).0, [255]);
}

#[test]
fn grey_bars_have_16_levels_from_black_to_white() {
    let fb = grey_bars();
    for n in 0..16u8 {
        let x = u16::from(n) * 117;
        assert_eq!(fb.pixel(x + 1, 1), Some(Gray4::new(n)));
        assert_eq!(fb.pixel(x + 115, 1402), Some(Gray4::new(n)));
    }
}

#[test]
fn grey_bars_match_the_golden_snapshot() {
    assert_snapshot("grey_bars", &grey_bars());
}

#[test]
fn offline_empty_nvs_matches_the_golden_snapshot_and_not_the_test_pattern() {
    let offline = offline_empty_nvs();
    assert_snapshot("offline_empty_nvs", &offline);
    assert_ne!(offline.bytes(), grey_bars().bytes());
}

#[test]
fn missing_golden_is_an_error() {
    let dir = temp_dir("missing");
    let err = check_snapshot(&dir, "none", &grey_bars(), false).unwrap_err();
    assert!(matches!(err, SnapshotError::Missing(_)));
    assert!(err.to_string().contains("UPDATE_SNAPSHOTS=1"));
}

#[test]
fn update_writes_a_golden_that_then_matches() {
    let dir = temp_dir("update");
    check_snapshot(&dir, "bars", &grey_bars(), true).unwrap();
    check_snapshot(&dir, "bars", &grey_bars(), false).unwrap();
    assert!(!dir.join("bars.diff.png").exists());
}

#[test]
fn mismatch_writes_a_diff_file_with_red_pixels() {
    let dir = temp_dir("mismatch");
    check_snapshot(&dir, "bars", &grey_bars(), true).unwrap();
    let mut changed = grey_bars();
    dot(&mut changed, 5, 7, 3);
    let err = check_snapshot(&dir, "bars", &changed, false).unwrap_err();
    let SnapshotError::Mismatch {
        changed: count,
        diff,
    } = &err
    else {
        panic!("expected a mismatch, got {err}");
    };
    assert_eq!(*count, 1);
    assert!(err.to_string().contains("1 pixels changed"));
    let diff = image::open(diff).unwrap().into_rgb8();
    assert_eq!(diff.get_pixel(5, 7).0, [255, 0, 0]);
    assert_eq!(diff.get_pixel(6, 7).0, [0, 0, 0]);
}

#[test]
fn a_golden_of_another_size_is_a_mismatch() {
    let small = GrayImage::from_pixel(2, 1, image::Luma([0]));
    let (image, count) = diff_image(&small, &to_gray_image(&grey_bars()));
    assert_eq!(count, 1872 * 1404 - 2);
    assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0]);
}

#[test]
fn a_broken_golden_is_an_io_error() {
    let dir = temp_dir("broken");
    std::fs::write(dir.join("bad.png"), b"not a png").unwrap();
    let err = check_snapshot(&dir, "bad", &grey_bars(), false).unwrap_err();
    assert!(err.to_string().starts_with("snapshot file error"));
}

#[test]
fn polish_sample_text_matches_the_golden_snapshot() {
    use e1003_core::text::{Align, FontId, draw_text, fit_ellipsis};
    let mut fb = FrameBuffer::new_boxed();
    let sample = "Zażółć gęślą jaźń";
    let lines = [
        (FontId::MonthTitle, 100),
        (FontId::Quote, 200),
        (FontId::EventTitle, 300),
        (FontId::AllDay, 400),
        (FontId::BioBody, 500),
        (FontId::CardTitleFull, 600),
    ];
    for (font, y) in lines {
        draw_text(
            &mut fb,
            font,
            Point::new(40, y),
            Align::Left,
            Gray4::BLACK,
            sample,
        );
    }
    let cut = fit_ellipsis(
        FontId::EventTitle,
        "Zażółć gęślą jaźń, zażółć gęślą jaźń",
        600,
    );
    draw_text(
        &mut fb,
        FontId::EventTitle,
        Point::new(40, 700),
        Align::Left,
        Gray4::BLACK,
        &cut,
    );
    let rect = Rectangle::new(Point::new(40, 760), Size::new(400, 120));
    fb.fill_solid(&rect, Gray4::BLACK).unwrap();
    draw_text(
        &mut fb,
        FontId::DayToday,
        Point::new(240, 840),
        Align::Center,
        Gray4::WHITE,
        "28",
    );
    draw_text(
        &mut fb,
        FontId::TimeStart,
        Point::new(1832, 840),
        Align::Right,
        Gray4::new(5),
        "07:45",
    );
    draw_text(
        &mut fb,
        FontId::CardAmountFull,
        Point::new(40, 1000),
        Align::Left,
        Gray4::BLACK,
        "450,00 zł",
    );
    draw_text(
        &mut fb,
        FontId::QuoteMark,
        Point::new(40, 1200),
        Align::Left,
        Gray4::BLACK,
        "„",
    );
    draw_text(
        &mut fb,
        FontId::TempTop,
        Point::new(400, 1200),
        Align::Left,
        Gray4::BLACK,
        "−12°",
    );
    assert_snapshot("text_polish_sample", &fb);
}

/// All icons at two sizes. Icons for black buttons get a black square behind them.
fn icon_sheet() -> FrameBuffer<Box<[u8]>> {
    use e1003_core::icons::{Icon, Style, draw};
    let icons = [
        Icon::Info,
        Icon::Close,
        Icon::Back,
        Icon::Prev,
        Icon::Next,
        Icon::NavFrame,
        Icon::PageDot { current: true },
        Icon::PageDot { current: false },
        Icon::HoldRing { percent: 0 },
        Icon::HoldRing { percent: 50 },
        Icon::HoldRing { percent: 100 },
        Icon::Saved,
        Icon::Skip,
        Icon::Pending,
        Icon::Overdue,
        Icon::Paid,
        Icon::Card,
        Icon::Cake,
        Icon::Battery {
            percent: 0,
            low: false,
        },
        Icon::Battery {
            percent: 60,
            low: false,
        },
        Icon::Battery {
            percent: 15,
            low: true,
        },
        Icon::Wifi { bars: 0 },
        Icon::Wifi { bars: 2 },
        Icon::Wifi { bars: 4 },
        Icon::Offline,
        Icon::Stale,
        Icon::ActivityDot,
    ];
    let mut fb = FrameBuffer::new_boxed();
    for (row, size) in [(0i32, 64u16), (2, 112)] {
        for (i, icon) in (0i32..).zip(icons) {
            let (x, y) = (40 + (i % 13) * 140, 40 + (row + i / 13) * 170);
            let dark = matches!(icon, Icon::HoldRing { .. } | Icon::Saved);
            if dark {
                let side = u32::from(size) + 16;
                fb.fill_solid(
                    &Rectangle::new(Point::new(x - 8, y - 8), Size::new(side, side)),
                    Gray4::BLACK,
                )
                .unwrap();
            }
            let style = if dark { Style::INVERTED } else { Style::NORMAL };
            draw(&mut fb, icon, Point::new(x, y), size, style).unwrap();
        }
    }
    fb
}

#[test]
fn icon_sheet_matches_the_golden_snapshot() {
    assert_snapshot("icons", &icon_sheet());
}

#[test]
fn status_bar_matches_the_golden_snapshot() {
    use e1003_core::status::{StatusIcons, battery_percent, draw_status};
    let mut fb = FrameBuffer::new_boxed();
    let icons = StatusIcons {
        offline: true,
        stale: true,
        low_battery: true,
    };
    draw_status(&mut fb, icons, battery_percent(3440));
    assert_snapshot("status_bar", &fb);
}

fn month_grid(view: e1003_core::month_grid::MonthGridView) -> FrameBuffer<Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    view.draw(&mut fb);
    fb
}

fn date(year: u16, month: u8, day: u8) -> e1003_core::contract::Date {
    e1003_core::contract::Date { year, month, day }
}

#[test]
fn month_grid_with_events_matches_the_golden_snapshot() {
    use e1003_core::month_grid::MonthGridView;
    let body = include_bytes!("../../e1003-core/tests/fixtures/valid/month-with-events.json");
    let data = e1003_core::contract::parse(body).unwrap();
    let today = data
        .events
        .first()
        .map_or(date(data.month.year, data.month.month, 1), |e| e.date);
    let selected = data.events.last().map_or(today, |e| e.date);
    assert_snapshot(
        "month_grid_events",
        &month_grid(MonthGridView::new(data.month, today, selected)),
    );
}

#[test]
fn empty_month_grid_matches_the_golden_snapshot() {
    use e1003_core::month_grid::MonthGridView;
    let body = include_bytes!("../../e1003-core/tests/fixtures/valid/empty-month.json");
    let data = e1003_core::contract::parse(body).unwrap();
    let first = date(data.month.year, data.month.month, 1);
    let view = MonthGridView {
        has_next: false,
        ..MonthGridView::new(data.month, first, first)
    };
    assert_snapshot("month_grid_empty", &month_grid(view));
}

#[test]
fn leap_february_grid_matches_the_golden_snapshot() {
    use e1003_core::contract::Month;
    use e1003_core::month_grid::MonthGridView;
    let feb = Month {
        year: 2028,
        month: 2,
    };
    let view = MonthGridView::new(feb, date(2028, 2, 29), date(2028, 2, 14));
    assert_snapshot("month_grid_leap_february", &month_grid(view));
}

#[test]
fn month_starting_sunday_grid_matches_the_golden_snapshot() {
    use e1003_core::contract::Month;
    use e1003_core::month_grid::MonthGridView;
    let nov = Month {
        year: 2026,
        month: 11,
    };
    let view = MonthGridView::new(nov, date(2026, 11, 1), date(2026, 11, 1));
    assert_snapshot("month_grid_starts_sunday", &month_grid(view));
}

mod day_list_snapshots {
    use super::*;
    use e1003_core::contract::{Child, Date, Event, Time};
    use e1003_core::day_list::DayListView;

    const DAY: Date = Date {
        year: 2031,
        month: 3,
        day: 4,
    };

    fn event(hour: u8, minute: u8, minutes: u16, title: &str, child: Child) -> Event {
        let end = u16::from(hour) * 60 + u16::from(minute) + minutes;
        Event {
            date: DAY,
            start: Some(Time { hour, minute }),
            end: u8::try_from(end / 60).ok().map(|h| Time {
                hour: h,
                minute: u8::try_from(end % 60).unwrap(),
            }),
            all_day: false,
            title: title.to_string(),
            child,
            with: Vec::new(),
            location: None,
            exam: false,
        }
    }

    fn render(events: &[Event], today: Date, hour: u8) -> FrameBuffer<Box<[u8]>> {
        let mut fb = FrameBuffer::new_boxed();
        DayListView::new(DAY, today, Time { hour, minute: 45 }, events).draw(&mut fb);
        fb
    }

    fn three() -> Vec<Event> {
        vec![
            event(8, 0, 45, "Matematyka", Child::M),
            event(12, 30, 60, "Obiad u sąsiadów", Child::T),
            event(16, 30, 60, "Basen", Child::A),
        ]
    }

    #[test]
    fn empty_day() {
        assert_snapshot("day_list_0", &render(&[], DAY, 12));
    }

    #[test]
    fn three_events_on_another_day() {
        assert_snapshot("day_list_3", &render(&three(), Date { day: 1, ..DAY }, 12));
    }

    #[test]
    fn twelve_events_with_all_day_on_one_page() {
        let mut events: Vec<Event> = (7u8..19)
            .map(|h| {
                event(
                    h,
                    0,
                    50,
                    "Zajęcia dodatkowe",
                    [Child::M, Child::A, Child::T][usize::from(h % 3)],
                )
            })
            .collect();
        let mut day_off = event(0, 0, 0, "Dzień wolny", Child::T);
        day_off.all_day = true;
        day_off.start = None;
        day_off.end = None;
        let mut fair = day_off.clone();
        fair.title = "Kiermasz w szkole".to_string();
        events.push(day_off);
        events.push(fair);
        assert_snapshot("day_list_12_one_page", &render(&events, DAY, 6));
        assert_snapshot(
            "day_list_12_other_day",
            &render(&events, Date { day: 1, ..DAY }, 6),
        );
    }

    #[test]
    fn current_event() {
        assert_snapshot("day_list_now", &render(&three(), DAY, 12));
    }

    #[test]
    fn long_titles() {
        let events = vec![
            event(
                9,
                0,
                60,
                "Bardzo długi tytuł wydarzenia, który na pewno nie zmieści się w jednej linii listy",
                Child::A,
            ),
            event(
                10,
                0,
                30,
                "ŻÓŁĆ ĘĄŚŃ zażółć gęślą jaźń — zażółć gęślą jaźń — zażółć gęślą jaźń",
                Child::Other,
            ),
        ];
        assert_snapshot("day_list_long_titles", &render(&events, DAY, 12));
    }

    #[test]
    fn dense_day_rows_fill_the_list_with_two_line_titles() {
        let long = "Zajęcia dodatkowe z matematyki w sali gimnastycznej po lekcjach";
        let mut events: Vec<Event> = (8u8..15).map(|h| event(h, 0, 50, long, Child::A)).collect();
        let mut day_off = event(
            0,
            0,
            0,
            "Dzień wolny od zajęć w szkole podstawowej",
            Child::T,
        );
        day_off.all_day = true;
        day_off.start = None;
        day_off.end = None;
        events.push(day_off);
        let mut fb = FrameBuffer::new_boxed();
        DayListView::new(DAY, DAY, Time { hour: 6, minute: 0 }, &events)
            .list_bottom(e1003_core::layout::LIST_TOP + e1003_core::layout::LIST_DENSE_H)
            .draw(&mut fb);
        assert_snapshot("day_list_dense_two_lines", &fb);
    }

    #[test]
    fn shared_event_two_markers() {
        let data =
            e1003_core::contract::parse(include_bytes!("../fixtures/shared-events.json")).unwrap();
        assert_snapshot("day_list_shared_events", &render(&data.events, DAY, 12));
    }
}

#[test]
fn idle_dot_snapshots() {
    use e1003_core::idle_dot::draw_dot;
    for (name, on) in [("idle_dot_on", true), ("idle_dot_off", false)] {
        let mut fb = FrameBuffer::new_boxed();
        draw_dot(&mut fb, true);
        draw_dot(&mut fb, on);
        assert_snapshot(name, &fb);
    }
}

#[test]
fn slot_snapshots() {
    use e1003_core::contract::Date;
    use e1003_core::slot::{SlotInput, SlotState, SlotView, draw_slot, slot_view};
    let body = include_bytes!("../../e1003-core/tests/fixtures/valid/quote.json");
    let data = e1003_core::contract::parse(body).unwrap();
    let quote = data.widgets.as_ref().and_then(|w| w.quote.as_ref());
    let today = Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let input = SlotInput {
        today,
        payments: &[],
        quote,
        has_weather: false,
        has_dress: false,
        hide_due_card: false,
        source: e1003_core::contract::DataSource::Fixture,
        qr: e1003_core::slot::QrSource::Own,
        rotation: None,
    };
    for (name, q) in [("slot_quote", quote), ("slot_fallback", None)] {
        let view = slot_view(
            &SlotInput { quote: q, ..input },
            SlotState {
                lower: e1003_core::slot::LowerWidgetView::Quote,
                step: None,
            },
        );
        assert_ne!(view, SlotView::Weather);
        let mut fb = FrameBuffer::new_boxed();
        let lower = e1003_core::layout::right_column_layout(0, false).lower;
        draw_slot(&mut fb, view, &SlotInput { quote: q, ..input }, 0, lower);
        assert_snapshot(name, &fb);
    }
}

#[test]
fn payment_slot_snapshots() {
    use e1003_core::contract::{Date, PayStatus, Payment};
    use e1003_core::slot::{SlotInput, SlotView, draw_slot};
    let body = include_str!("../../e1003-core/tests/fixtures/valid/payment-qr.json");
    let data = e1003_core::contract::parse(body.as_bytes()).unwrap();
    let mut payments: Vec<Payment> = data.widgets.unwrap().payments.unwrap();
    assert_eq!(payments.len(), 3);
    assert!(payments.iter().all(|p| p.qr.is_some()));
    let today = Date {
        year: 2031,
        month: 3,
        day: 10,
    };
    let input = |payments: &'static [Payment]| SlotInput {
        today,
        payments,
        quote: None,
        has_weather: false,
        has_dress: false,
        hide_due_card: false,
        source: e1003_core::contract::DataSource::Fixture,
        qr: e1003_core::slot::QrSource::Own,
        rotation: None,
    };
    let upcoming = payments.split_off(1);
    let card: &'static [Payment] = Box::leak(payments.into_boxed_slice());
    let preview: &'static [Payment] = Box::leak(upcoming.into_boxed_slice());
    assert!(card.iter().all(|p| p.status == PayStatus::Pending));
    for (name, view, hold, list) in [
        ("slot_payment_card", SlotView::PaymentCard(0), 0, card),
        ("slot_payment_card_hold", SlotView::PaymentCard(0), 60, card),
        ("slot_payment_preview", SlotView::PaymentPreview, 0, preview),
    ] {
        let mut fb = FrameBuffer::new_boxed();
        let lower = e1003_core::layout::right_column_layout(0, false).lower;
        draw_slot(&mut fb, view, &input(list), hold, lower);
        assert_snapshot(name, &fb);
    }
}

#[test]
fn weather_now_snapshots() {
    use e1003_core::weather_now::draw_weather_now;
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../e1003-core/tests/fixtures/valid/"
    );
    for name in ["sun", "cloud", "rain", "snow", "missing"] {
        let file = if name == "missing" {
            "empty-month.json".into()
        } else {
            format!("weather-{name}.json")
        };
        let body = std::fs::read(format!("{dir}{file}")).unwrap();
        let data = e1003_core::contract::parse(&body).unwrap();
        let mut fb = FrameBuffer::new_boxed();
        draw_weather_now(&mut fb, data.weather_now, false);
        assert_snapshot(&format!("weather_now_{name}"), &fb);
    }
}

#[test]
fn meteogram_snapshots() {
    use e1003_core::contract::Date;
    use e1003_core::meteogram::draw_meteogram;
    use e1003_core::slot::{SlotInput, SlotState, SlotView, draw_slot, slot_view};
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../e1003-core/tests/fixtures/valid/"
    );
    let today = Date {
        year: 2031,
        month: 2,
        day: 10,
    };
    for name in [
        "normal", "negative", "dry", "heavy", "single", "evening", "empty",
    ] {
        let body = std::fs::read(format!("{dir}hourly-{name}.json")).unwrap();
        let data = e1003_core::contract::parse(&body).unwrap();
        let input = SlotInput {
            today,
            payments: &[],
            quote: None,
            has_weather: !data.weather_hourly.is_empty(),
            has_dress: false,
            hide_due_card: false,
            source: e1003_core::contract::DataSource::Fixture,
            qr: e1003_core::slot::QrSource::Own,
            rotation: None,
        };
        let view = slot_view(&input, SlotState::default());
        let want = if name == "empty" {
            SlotView::Fallback
        } else {
            SlotView::Weather
        };
        assert_eq!(view, want, "{name}");
        let mut fb = FrameBuffer::new_boxed();
        let lower = e1003_core::layout::right_column_layout(0, false).lower;
        let slot = e1003_core::layout::slot_content_rect(lower);
        draw_slot(&mut fb, view, &input, 0, lower);
        draw_meteogram(&mut fb, &data.weather_hourly, slot);
        assert_snapshot(&format!("meteogram_{name}"), &fb);
    }
}

fn dress_snapshot_today() -> e1003_core::contract::Date {
    e1003_core::contract::Date {
        year: 2031,
        month: 3,
        day: 10,
    }
}

fn dress_item(
    icon: e1003_core::contract::DressIcon,
    take: bool,
) -> e1003_core::contract::DressItem {
    e1003_core::contract::DressItem { icon, take }
}

fn dress_slot_snapshot(name: &str, dress: &e1003_core::contract::Dress) {
    use e1003_core::dress::draw_dress;
    use e1003_core::slot::{SlotInput, SlotView, draw_slot};
    let input = SlotInput {
        today: dress_snapshot_today(),
        payments: &[],
        quote: None,
        has_weather: true,
        has_dress: true,
        hide_due_card: false,
        source: e1003_core::contract::DataSource::Fixture,
        qr: e1003_core::slot::QrSource::Own,
        rotation: None,
    };
    let lower = e1003_core::layout::right_column_layout(0, false).lower;
    let slot = e1003_core::layout::slot_content_rect(lower);
    let mut fb = FrameBuffer::new_boxed();
    draw_slot(&mut fb, SlotView::Clothes, &input, 0, lower);
    draw_dress(&mut fb, dress, slot);
    assert_snapshot(name, &fb);
}

#[test]
fn dress_snapshot_icon_only() {
    use e1003_core::contract::dress_for_today;
    use e1003_core::contract::parse;
    let body = include_bytes!("../../e1003-core/tests/fixtures/valid/dress-four.json");
    let data = parse(body).unwrap();
    let dress = dress_for_today(data.dress.as_ref(), dress_snapshot_today()).unwrap();
    dress_slot_snapshot("dress_four_icons", dress);
}

#[test]
fn dress_snapshot_cold_set() {
    use e1003_core::contract::{Dress, DressIcon};
    let dress = Dress {
        date: dress_snapshot_today(),
        temp_c: 2,
        items: vec![
            dress_item(DressIcon::Jacket, true),
            dress_item(DressIcon::Hat, true),
            dress_item(DressIcon::Gloves, true),
            dress_item(DressIcon::Scarf, true),
        ],
    };
    dress_slot_snapshot("dress_cold_set", &dress);
}

#[test]
fn dress_snapshot_rain_set() {
    use e1003_core::contract::{Dress, DressIcon};
    let dress = Dress {
        date: dress_snapshot_today(),
        temp_c: 8,
        items: vec![
            dress_item(DressIcon::Umbrella, true),
            dress_item(DressIcon::Raincoat, true),
            dress_item(DressIcon::Boots, true),
            dress_item(DressIcon::Layer, false),
        ],
    };
    dress_slot_snapshot("dress_rain_set", &dress);
}

#[test]
fn mic_test_prompt_screen() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Prompt);
    assert_snapshot("mic_test_prompt", &fb);
}

#[test]
fn mic_test_recording_screen() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Recording { left: Some(5) });
    assert_snapshot("mic_test_recording", &fb);
}

#[test]
fn mic_test_recording_countdown_band() {
    use e1003_core::mic_test::{Screen, draw, draw_countdown};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Recording { left: Some(5) });
    draw_countdown(&mut fb, 2);
    assert_snapshot("mic_test_recording_2", &fb);
}

#[test]
fn mic_test_recording_screen_without_countdown() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Recording { left: None });
    assert_snapshot("mic_test_recording_plain", &fb);
}

fn mic_capture(window_rms: u16) -> e1003_core::mic_test::Capture {
    e1003_core::mic_test::Capture {
        recording: 3,
        window_rms,
        rms: window_rms / 2,
        peak: 4660,
        clipped: 0,
        threshold: e1003_core::mic_test::MIC_HEARD_RMS,
    }
}

#[test]
fn mic_test_result_heard_you_screen() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Result(mic_capture(180)));
    assert_snapshot("mic_test_result", &fb);
}

#[test]
fn mic_test_result_too_quiet_screen() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Result(mic_capture(12)));
    assert_snapshot("mic_test_result_quiet", &fb);
}

#[test]
fn mic_test_sleeping_screen() {
    use e1003_core::mic_test::{Screen, draw};
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Sleeping);
    assert_snapshot("mic_test_sleeping", &fb);
}
