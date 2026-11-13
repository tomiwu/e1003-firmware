use alloc::format;
use alloc::string::String;

use super::*;
use crate::contract::{Date, Time, parse};
use crate::framebuffer::{Area, WIDTH};
use crate::layout::RightColumnSplit;
use crate::layout::{ACTIVITY_DOT, Rect, WEATHER_BUTTON};
use crate::slot::SLOT;

const BODY: &[u8] = br#"{"v":1,"month":"2031-03","events":[
{"date":"2031-03-10","start":"09:00","title":"Invented lesson","child":"M"}],
"weather":{"now":{"temp":7,"icon":61}}}"#;

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

fn home(data: &Data) -> Home<'_> {
    Home {
        data,
        today: TODAY,
        now: Time {
            hour: 10,
            minute: 30,
        },
        month: TODAY.month(),
        selected: TODAY,
        slot: SlotState::default(),
        overlay: Overlay::None,
        hold: 0,
        icons: StatusIcons::default(),
        battery: Some(80),
        dot: false,
    }
}

fn dark_pixels(fb: &FrameBuffer<Box<[u8]>>, r: Rect) -> usize {
    (r.y..r.y + r.h)
        .flat_map(|y| (r.x..r.x + r.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?))
        .filter(|p| p.luma() < 15)
        .count()
}

fn invented_day_events(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| {
            format!(
                r#"{{"date":"2031-03-10","start":"{:02}:00","title":"Invented {i}","child":"M"}}"#,
                8 + i
            )
        })
        .collect()
}

fn parse_n_events(n: usize) -> Data {
    let body = format!(
        r#"{{"v":1,"month":"2031-03","events":[{}],"widgets":{{"quote":{{"text":"Invented.","author":"Invented"}}}}}}"#,
        invented_day_events(n).join(",")
    );
    parse(body.as_bytes()).unwrap()
}

#[test]
fn right_column_split_at_eight_nine_and_ten_events() {
    for (n, split) in [
        (8, RightColumnSplit::Normal),
        (9, RightColumnSplit::Dense),
        (10, RightColumnSplit::Dense),
    ] {
        let data = parse_n_events(n);
        let h = home(&data);
        assert_eq!(h.right_column_layout().split, split, "{n} events");
    }
}

#[test]
fn ten_events_in_dense_split_show_all_without_more() {
    let data = parse_n_events(10);
    let h = home(&data);
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Dense);
    let fit = h.day_list().fit();
    assert_eq!(fit.more, 0);
    assert_eq!(fit.shown, 10);
    assert!(h.slot_content().h > 0, "quote slot stays visible");
}

#[test]
fn dense_day_weather_view_uses_normal_split_and_fits_ten_events() {
    let data = parse_n_events(10);
    let mut h = home(&data);
    h.slot.lower = crate::slot::LowerWidgetView::Clothes;
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Normal);
    let fit = h.day_list().fit();
    assert_eq!(
        fit.more, 0,
        "ten events use a smaller ladder step in 2/3 room"
    );
    assert_eq!(fit.shown, 10);
}

#[test]
fn dense_day_quote_returns_to_dense_split_after_weather() {
    let data = parse_n_events(10);
    let mut h = home(&data);
    h.slot.lower = crate::slot::LowerWidgetView::Meteogram;
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Normal);
    h.slot.lower = crate::slot::LowerWidgetView::Quote;
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Dense);
}

#[test]
fn parts_of_the_home_screen_are_painted() {
    let data = parse(BODY).unwrap();
    let fb = home(&data).render();
    assert!(dark_pixels(&fb, Rect::new(0, 114, 680, 800)) > 100, "grid");
    assert!(
        dark_pixels(&fb, Rect::new(682, 114, 1190, 600)) > 100,
        "day list"
    );
    assert!(dark_pixels(&fb, SLOT) > 100, "slot");
    assert!(
        dark_pixels(
            &fb,
            Rect::new(
                WEATHER_BUTTON.x,
                0,
                i32::from(WIDTH) - WEATHER_BUTTON.x,
                110
            )
        ) > 50,
        "top bar"
    );
}

#[test]
fn dot_follows_the_flag() {
    let data = parse(BODY).unwrap();
    let mut h = home(&data);
    assert_eq!(dark_pixels(&h.render(), ACTIVITY_DOT), 0);
    h.dot = true;
    assert!(dark_pixels(&h.render(), ACTIVITY_DOT) > 50);
}

#[test]
fn weather_now_is_drawn_only_when_the_contract_has_it() {
    let data = parse(BODY).unwrap();
    let with = dark_pixels(&home(&data).render(), WEATHER_BUTTON);
    let bare = parse(br#"{"v":1,"month":"2031-03","events":[]}"#).unwrap();
    let without = dark_pixels(&home(&bare).render(), WEATHER_BUTTON);
    assert!(with > without);
    assert_eq!(without, 0);
}

#[test]
fn status_icons_follow_the_input() {
    let data = parse(BODY).unwrap();
    let mut h = home(&data);
    let plain = h.render();
    h.icons.offline = true;
    assert_ne!(plain.bytes(), h.render().bytes());
}

#[test]
fn render_is_deterministic_and_main_repaints_the_right_column() {
    let data = parse(BODY).unwrap();
    let h = home(&data);
    assert_eq!(h.render().bytes(), h.render().bytes());
    let mut fb = FrameBuffer::new_boxed();
    h.draw_base(&mut fb);
    let before = dark_pixels(&fb, SLOT);
    h.draw_main(&mut fb);
    assert!(dark_pixels(&fb, SLOT) > before);
}

#[test]
fn weather_view_draws_the_close_button_and_frames_the_weather_chip() {
    let body = br#"{"v":1,"month":"2031-03","events":[],
"weather":{"now":{"temp":7,"icon":61},
"hourly":[{"time":"10:00","temp":7,"precip":0.0,"icon":2},
{"time":"11:00","temp":8,"precip":0.5,"icon":61}]}}"#;
    let data = parse(body).unwrap();
    let mut h = home(&data);
    h.slot.lower = crate::slot::LowerWidgetView::Meteogram;
    assert_eq!(h.view(), SlotView::Weather);
    let open = h.render();
    h.slot.lower = crate::slot::LowerWidgetView::Quote;
    assert_ne!(open.bytes(), h.render().bytes());
}

fn view(utc_secs: u64, last_good: u64) -> BootView {
    BootView {
        utc: crate::clock::from_unix(utc_secs).unwrap(),
        last_good,
        offline: false,
        dot: false,
        battery: None,
    }
}

#[test]
fn at_boot_shows_the_local_day_and_time() {
    let data = parse(BODY).unwrap();
    let noon = crate::clock::to_unix(crate::clock::DateTime {
        date: TODAY,
        time: Time {
            hour: 10,
            minute: 0,
        },
        second: 0,
    });
    let h = Home::at_boot(&data, &view(noon, noon));
    assert_eq!(h.selected, h.today);
    assert_eq!(h.month, h.today.month());
    assert_eq!(h.today, TODAY);
    assert!(!h.icons.offline && !h.icons.stale && !h.dot);
}

#[test]
fn at_boot_flags_offline_dot_and_old_data() {
    let data = parse(BODY).unwrap();
    let now = crate::clock::to_unix(crate::clock::DateTime {
        date: TODAY,
        time: Time {
            hour: 10,
            minute: 0,
        },
        second: 0,
    });
    let mut v = view(now, now - crate::status::STALE_AFTER_S.unsigned_abs() - 1);
    v.offline = true;
    v.dot = true;
    let h = Home::at_boot(&data, &v);
    assert!(h.icons.offline && h.icons.stale && h.dot);
}

#[test]
fn at_boot_keeps_the_stale_flag_of_the_contract() {
    let data = parse(br#"{"v":1,"month":"2031-03","events":[],"stale":true}"#).unwrap();
    assert!(data.stale);
    let h = Home::at_boot(&data, &view(1_900_000_000, 1_900_000_000));
    assert!(h.icons.stale);
}

#[test]
fn state_hash_changes_with_the_data_hash_and_the_icons_not_with_the_dot() {
    let data = parse(BODY).unwrap();
    let mut h = home(&data);
    let base = h.state_hash(1);
    assert_ne!(base, h.state_hash(2));
    h.dot = true;
    assert_eq!(base, h.state_hash(1));
    h.icons.offline = true;
    assert_ne!(base, h.state_hash(1));
}

#[test]
fn at_boot_takes_the_battery_from_the_view() {
    let data = parse(BODY).unwrap();
    let mut v = view(1_700_000_000, 1_700_000_000);
    assert_eq!(Home::at_boot(&data, &v).battery, None);
    v.battery = Some(15);
    let h = Home::at_boot(&data, &v);
    assert_eq!(h.battery, Some(15));
    assert!(h.icons.low_battery);
    v.battery = Some(80);
    assert!(!Home::at_boot(&data, &v).icons.low_battery);
}

/// Partial path used by the firmware when `content.damage` is set (issues 214, 229, 236):
/// copy the front frame, then redraw only the parts that `regions` touch.
fn partial_redraw(
    home: &Home<'_>,
    front: &FrameBuffer<Box<[u8]>>,
    regions: &[Area],
) -> FrameBuffer<Box<[u8]>> {
    let mut back = FrameBuffer::new_boxed();
    back.copy_from(front);
    home.draw_marked(&mut back, Some(regions), &mut |_| {});
    back
}

/// The regions of a lower-widget tap, as `Home::tap` gives them.
fn lower_tap_regions(home: &Home<'_>, before_split: RightColumnSplit) -> Vec<Area> {
    let col = home.right_column_layout();
    crate::status::chips::chip_slot_and_list_if_split_changed(
        before_split,
        col.list,
        col.lower,
        col.split,
    )
    .into_iter()
    .map(nav::area)
    .collect()
}

/// One step of a lower-widget tap sequence.
fn set_lower(home: &mut Home<'_>, lower: crate::slot::LowerWidgetView) {
    home.slot.lower = lower;
}

/// A tap that changes only the lower widget (no split move) draws the chrome and the lower
/// widget only, and the frame still equals a full draw. No pixel of the view before stays:
/// clothes, quote and meteogram follow each other in every order (issue 236).
#[test]
fn lower_only_tap_draw_skips_the_list_and_equals_a_full_draw() {
    use crate::slot::LowerWidgetView::{Clothes, Meteogram, Quote};
    let body = String::from_utf8(BODY.to_vec()).unwrap().replace(
        r#""weather":{"now":{"temp":7,"icon":61}}"#,
        r#""widgets":{"quote":{"text":"Invented.","author":"Invented","bio":"Invented bio."}},
        "weather":{"now":{"temp":7,"icon":61},"hourly":[
        {"time":"10:00","temp":7,"precip":0.0,"icon":2},
        {"time":"11:00","temp":8,"precip":0.5,"icon":61}]}"#,
    );
    let data = parse(body.as_bytes()).unwrap();
    let mut h = home(&data);
    let mut front = h.render();
    let mut views = Vec::new();
    let steps = [
        Clothes, Quote, Meteogram, Clothes, Meteogram, Quote, Clothes, Quote,
    ];
    for lower in steps {
        let before_split = h.right_column_layout().split;
        set_lower(&mut h, lower);
        let regions = lower_tap_regions(&h, before_split);
        assert_eq!(h.tap_scope(&regions), TapScope::Lower, "{lower:?}");
        let mut parts = Vec::new();
        let mut back = FrameBuffer::new_boxed();
        back.copy_from(&front);
        h.draw_marked(&mut back, Some(&regions), &mut |p| parts.push(p));
        assert_eq!(parts, [DrawPart::Chrome, DrawPart::List, DrawPart::Lower]);
        assert!(back.bytes() == h.render().bytes(), "{lower:?}");
        front = back;
        views.push(h.view());
    }
    for view in [SlotView::Clothes, SlotView::Weather, SlotView::Quote] {
        assert!(views.contains(&view), "{view:?} was not drawn");
    }
}

/// The lower-only draw does not paint the day list: a mark in the list of the front copy
/// stays. The right-column draw of a split move removes it.
#[test]
fn lower_only_tap_draw_does_not_touch_the_list_rows() {
    let data = parse_n_events(1);
    let mut h = home(&data);
    let list = h.right_column_layout().list;
    let mark = Rect::new(list.x + 40, list.y + list.h - 30, 8, 8);
    let mut front = h.render();
    let _ = front.fill_solid(&mark.rectangle(), Gray4::new(3));
    h.slot.lower = crate::slot::LowerWidgetView::Meteogram;
    let lower_only = lower_tap_regions(&h, RightColumnSplit::Normal);
    let back = partial_redraw(&h, &front, &lower_only);
    assert_eq!(dark_pixels(&back, mark), 64);
    let with_list = lower_tap_regions(&h, RightColumnSplit::Dense);
    assert_eq!(h.tap_scope(&with_list), TapScope::RightColumn);
    let back = partial_redraw(&h, &front, &with_list);
    assert_eq!(dark_pixels(&back, mark), 0);
    assert_eq!(back.bytes(), h.render().bytes());
}

/// A region in the left column (a day tap, a month tap) draws the whole frame, and a payment
/// overlay never takes the lower-only path. No regions give the full draw.
#[test]
fn tap_scope_follows_the_regions_and_the_overlay() {
    let data = parse_n_events(1);
    let mut h = home(&data);
    let front = h.render();
    h.selected = Date { day: 12, ..TODAY };
    let cell = nav::grid_cell(&h, h.selected).unwrap();
    let day_tap = [nav::area(h.right_column_layout().list), nav::area(cell)];
    assert_eq!(h.tap_scope(&day_tap), TapScope::Frame);
    assert_eq!(
        partial_redraw(&h, &front, &day_tap).bytes(),
        h.render().bytes()
    );
    let lower = lower_tap_regions(&h, RightColumnSplit::Normal);
    h.overlay = Overlay::List { page: 0 };
    assert_eq!(h.tap_scope(&lower), TapScope::RightColumn);
    let mut full = FrameBuffer::new_boxed();
    let _ = full.fill_solid(&Rect::new(0, 0, 400, 400).rectangle(), Gray4::BLACK);
    let mut parts = Vec::new();
    h.draw_marked(&mut full, None, &mut |p| parts.push(p));
    assert_eq!(parts, [DrawPart::Chrome, DrawPart::List, DrawPart::Lower]);
    assert_eq!(full.bytes(), h.render().bytes());
}

fn dense_quote_weather_data() -> Data {
    let body = format!(
        r#"{{"v":1,"month":"2031-03","events":[{}],"widgets":{{"quote":{{"text":"Invented.","author":"Invented"}}}},"weather":{{"now":{{"temp":7,"icon":61}},"hourly":[{{"time":"10:00","temp":7,"precip":0.0,"icon":2}},{{"time":"11:00","temp":8,"precip":0.5,"icon":61}}]}}}}"#,
        invented_day_events(10).join(",")
    );
    parse(body.as_bytes()).unwrap()
}

/// A dense day of 14 events: the rows stay at the last ladder step with `+N` in the 3/4 and
/// the 2/3 split, so the top rows of the day list do not change when the split moves. With
/// fewer events the rows fill the room of each split (issue 201) and all list rows change.
fn overflow_quote_weather_data() -> Data {
    let body = format!(
        r#"{{"v":1,"month":"2031-03","events":[{}],"widgets":{{"quote":{{"text":"Invented.","author":"Invented"}}}},"weather":{{"now":{{"temp":7,"icon":61}},"hourly":[{{"time":"10:00","temp":7,"precip":0.0,"icon":2}},{{"time":"11:00","temp":8,"precip":0.5,"icon":61}}]}}}}"#,
        invented_day_events(14).join(",")
    );
    parse(body.as_bytes()).unwrap()
}

/// After tap W (quote → clothes) and tap W then Q (clothes → quote), a partial redraw must
/// match a full draw pixel for pixel (issue 229).
#[test]
fn partial_redraw_matches_full_draw_after_weather_and_quote_taps() {
    let data = dense_quote_weather_data();
    let mut h = home(&data);
    assert_eq!(h.slot.lower, crate::slot::LowerWidgetView::Quote);
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Dense);

    let front = h.render();
    h.slot.lower = crate::slot::LowerWidgetView::Clothes;
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Normal);
    let regions = lower_tap_regions(&h, RightColumnSplit::Dense);
    assert_eq!(h.tap_scope(&regions), TapScope::RightColumn);
    let after_w = partial_redraw(&h, &front, &regions);
    assert_eq!(
        after_w.bytes(),
        h.render().bytes(),
        "partial after tap W must match full draw"
    );

    let front_clothes = after_w;
    h.slot.lower = crate::slot::LowerWidgetView::Quote;
    assert_eq!(h.right_column_layout().split, RightColumnSplit::Dense);
    let regions = lower_tap_regions(&h, RightColumnSplit::Normal);
    let after_q = partial_redraw(&h, &front_clothes, &regions);
    assert_eq!(
        after_q.bytes(),
        h.render().bytes(),
        "partial after tap W then Q must match full draw"
    );
}

fn stack_area() -> Area {
    let r = layout::RIGHT_COLUMN_STACK;
    Area {
        x: u16::try_from(r.x).unwrap(),
        y: u16::try_from(r.y).unwrap(),
        w: u16::try_from(r.w).unwrap(),
        h: u16::try_from(r.h).unwrap(),
    }
}

fn commit(
    front: &FrameBuffer<Box<[u8]>>,
    back: &FrameBuffer<Box<[u8]>>,
    areas: &[Area],
) -> FrameBuffer<Box<[u8]>> {
    let mut frames = crate::framebuffer::Frames {
        front: FrameBuffer::new_boxed(),
        back: FrameBuffer::new_boxed(),
    };
    frames.front.copy_from(front);
    frames.back.copy_from(back);
    frames.commit(areas);
    frames.front
}

/// Tap W (3/4 → 2/3) and tap Q (2/3 → 3/4): the row diff skips the unchanged top rows of the
/// day list, and the committed damage still equals a full draw (issue 231). The day has `+N`
/// rows in both splits (see [`overflow_quote_weather_data`]).
#[test]
fn split_move_row_diff_sends_only_the_changed_band() {
    use crate::slot::LowerWidgetView::{Clothes, Quote};
    let data = overflow_quote_weather_data();
    let mut h = home(&data);
    let stack = stack_area();
    for (from, to) in [(Quote, Clothes), (Clothes, Quote)] {
        h.slot.lower = from;
        let before = h.render();
        let before_split = h.right_column_layout().split;
        h.slot.lower = to;
        let col = h.right_column_layout();
        assert_ne!(before_split, col.split);
        let rects = lower_tap_regions(&h, before_split);
        let back = partial_redraw(&h, &before, &rects);
        let damage = crate::framebuffer::damage_in_all(&before, &back, &rects);
        let band: Vec<&Area> = damage.iter().filter(|a| a.y >= stack.y).collect();
        let top = band.iter().map(|a| a.y).min().unwrap();
        assert!(top > stack.y + 100, "top {top}");
        let rows: u16 = band.iter().map(|a| a.h).sum();
        assert!(rows < stack.h, "rows {rows}");
        assert!(damage.iter().all(|a| a.x % 4 == 0 && a.w % 4 == 0));
        assert_eq!(commit(&before, &back, &damage).bytes(), h.render().bytes());
    }
}

/// The marked draw calls the mark after the day list and after the lower widget, and draws
/// the same frame as `draw_main` (issue 231 timing log).
#[test]
fn draw_main_marked_marks_list_then_lower() {
    let data = dense_quote_weather_data();
    let mut h = home(&data);
    for overlay in [Overlay::None, Overlay::List { page: 0 }] {
        h.overlay = overlay;
        let mut plain = FrameBuffer::new_boxed();
        h.draw_main(&mut plain);
        let mut marked = FrameBuffer::new_boxed();
        let mut parts = Vec::new();
        h.draw_main_marked(&mut marked, &mut |p| parts.push(p));
        assert_eq!(parts, [DrawPart::List, DrawPart::Lower]);
        assert_eq!(marked.bytes(), plain.bytes());
    }
}

/// Issue 246: the 5th tap W or Q since the last full GC16 loads only the row-diff areas and
/// starts one display (one GC16 waveform) on their bounding rectangle. The full GC16 is due
/// for the idle loop, not for the tap.
#[test]
fn tap_loads_the_row_diff_and_starts_one_display() {
    use crate::refresh_policy::{
        LocalTime, RefreshCounters, RefreshMode, RefreshReason, display_steps, full_due,
        refresh_plan,
    };
    use crate::slot::LowerWidgetView::{Clothes, Quote};
    let data = overflow_quote_weather_data();
    let mut h = home(&data);
    let counters = RefreshCounters {
        partials: crate::refresh_policy::FULL_EVERY - 1,
        last_init_day: Some(TODAY),
        shown_hash: Some(1),
    };
    let now = LocalTime {
        date: TODAY,
        hour: 10,
        minute: 30,
    };
    for (from, to) in [(Quote, Clothes), (Clothes, Quote)] {
        h.slot.lower = from;
        let before = h.render();
        let before_split = h.right_column_layout().split;
        h.slot.lower = to;
        let rects = lower_tap_regions(&h, before_split);
        let back = partial_redraw(&h, &before, &rects);
        let damage = crate::framebuffer::damage_in_all(&before, &back, &rects);
        let plan = refresh_plan(&damage, &counters, RefreshReason::ViewChange, now, 2);
        assert!(plan.steps.iter().all(|s| s.area != Area::FULL), "{plan:?}");
        assert!(full_due(&plan.counters));
        let shows = display_steps(&plan.steps);
        assert_eq!(shows.len(), 1, "one display call: {shows:?}");
        assert_eq!(shows[0].mode, RefreshMode::Gc16);
        let loads: Vec<Area> = plan.steps.iter().map(|s| s.area).collect();
        let bytes: usize = loads
            .iter()
            .map(|a| usize::from(a.w) / 2 * usize::from(a.h))
            .sum();
        let display_bytes = usize::from(shows[0].area.w) / 2 * usize::from(shows[0].area.h);
        assert!(
            bytes * 2 < display_bytes,
            "{bytes} B loaded, {display_bytes} B shown"
        );
        assert_eq!(commit(&before, &back, &loads).bytes(), h.render().bytes());
    }
}

/// Issue 251: on a dense day of 10 events the rows fill the room of each split, so a split
/// move changes every list row (the device loaded 748 KB for W and 710 KB for Q; this
/// fixture gave 748610 B in 4 loads before). The tap loads only tight row-diff areas: not
/// more than 56 % of these bytes, with one GC16 display.
#[test]
fn split_move_on_a_dense_day_loads_tight_areas_with_one_display() {
    use crate::refresh_policy::{
        LocalTime, RefreshCounters, RefreshMode, RefreshReason, display_steps, refresh_plan,
    };
    use crate::slot::LowerWidgetView::{Clothes, Quote};
    let data = dense_quote_weather_data();
    let mut h = home(&data);
    let counters = RefreshCounters {
        partials: 1,
        last_init_day: Some(TODAY),
        shown_hash: Some(1),
    };
    let now = LocalTime {
        date: TODAY,
        hour: 10,
        minute: 30,
    };
    for (from, to) in [(Quote, Clothes), (Clothes, Quote)] {
        h.slot.lower = from;
        let before = h.render();
        let before_split = h.right_column_layout().split;
        h.slot.lower = to;
        assert_ne!(before_split, h.right_column_layout().split);
        let rects = lower_tap_regions(&h, before_split);
        let back = partial_redraw(&h, &before, &rects);
        let damage = crate::framebuffer::damage_in_all(&before, &back, &rects);
        let plan = refresh_plan(&damage, &counters, RefreshReason::ViewChange, now, 2);
        let loads: Vec<Area> = plan.steps.iter().map(|s| s.area).collect();
        let bytes: usize = loads
            .iter()
            .map(|a| usize::from(a.w) / 2 * usize::from(a.h))
            .sum();
        assert!(bytes <= 420_000, "{bytes} B in {} loads", loads.len());
        assert!(loads.len() <= 64, "{} loads", loads.len());
        let shows = display_steps(&plan.steps);
        assert_eq!(shows.len(), 1, "one display call: {shows:?}");
        assert_eq!(shows[0].mode, RefreshMode::Gc16);
        assert_eq!(commit(&before, &back, &loads).bytes(), h.render().bytes());
        assert_eq!(commit(&before, &back, &damage).bytes(), h.render().bytes());
    }
}
