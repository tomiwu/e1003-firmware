use alloc::vec;
use alloc::vec::Vec;

use proptest::prelude::*;

use crate::layout::{METEOGRAM_CHIP, QUOTE_CHIP, Rect, WEATHER_BUTTON};

use super::*;

fn rect_area(r: Rect) -> Area {
    Area {
        x: u16::try_from(r.x).unwrap_or(0),
        y: u16::try_from(r.y).unwrap_or(0),
        w: u16::try_from(r.w).unwrap_or(0),
        h: u16::try_from(r.h).unwrap_or(0),
    }
}

const TODAY: Date = Date {
    year: 2026,
    month: 11,
    day: 10,
};
const A: Area = Area {
    x: 8,
    y: 16,
    w: 88,
    h: 88,
};
const B: Area = Area {
    x: 716,
    y: 116,
    w: 1120,
    h: 676,
};

fn at(date: Date, hour: u8, minute: u8) -> LocalTime {
    LocalTime { date, hour, minute }
}

fn noon() -> LocalTime {
    at(TODAY, 12, 0)
}

fn counters(partials: u8) -> RefreshCounters {
    RefreshCounters {
        partials,
        last_init_day: Some(TODAY),
        shown_hash: Some(1),
    }
}

fn modes(plan: &RefreshPlan) -> Vec<RefreshMode> {
    plan.steps.iter().map(|s| s.mode).collect()
}

#[test]
fn press_is_du_on_the_damage() {
    let plan = refresh_plan(&[A, B], &counters(0), RefreshReason::Press, noon(), 2);
    assert_eq!(
        plan.steps,
        vec![
            Step {
                area: A,
                mode: RefreshMode::Du
            },
            Step {
                area: B,
                mode: RefreshMode::Du
            }
        ]
    );
    assert_eq!(
        plan.counters,
        RefreshCounters {
            partials: 1,
            shown_hash: Some(2),
            ..counters(0)
        }
    );
}

#[test]
fn view_change_is_gc16_on_each_damage_area() {
    let plan = refresh_plan(&[B], &counters(3), RefreshReason::ViewChange, noon(), 2);
    assert_eq!(
        plan.steps,
        vec![Step {
            area: B,
            mode: RefreshMode::Gc16
        }]
    );
    assert_eq!(plan.counters.partials, 4);
}

#[test]
fn merge_damage_drops_a_contained_rectangle() {
    let outer = Area {
        x: 716,
        y: 116,
        w: 1120,
        h: 1272,
    };
    let inner = Area {
        x: 716,
        y: 964,
        w: 1120,
        h: 424,
    };
    assert_eq!(merge_damage(&[outer, inner]), vec![outer]);
    assert_eq!(merge_damage(&[inner, outer]), vec![outer]);
}

#[test]
fn split_change_merges_to_one_right_column_step() {
    let quote = rect_area(QUOTE_CHIP);
    let weather = rect_area(WEATHER_BUTTON);
    let list = Area {
        x: 716,
        y: 116,
        w: 1120,
        h: 848,
    };
    let lower = Area {
        x: 716,
        y: 964,
        w: 1120,
        h: 424,
    };
    let plan = refresh_plan(
        &[quote, weather, rect_area(METEOGRAM_CHIP), lower, list],
        &counters(0),
        RefreshReason::ViewChange,
        noon(),
        2,
    );
    let right = Area {
        x: 716,
        y: 116,
        w: 1120,
        h: 1272,
    };
    let areas: Vec<_> = plan.steps.iter().map(|s| s.area).collect();
    assert_eq!(
        areas.iter().filter(|a| a.x == 716).count(),
        1,
        "one right-column step, got {areas:?}"
    );
    assert!(areas.contains(&right), "merged stack missing: {areas:?}");
    assert!(plan.steps.iter().all(|s| s.mode == RefreshMode::Gc16));
}

#[test]
fn view_change_without_split_gives_chips_and_widget() {
    let quote = rect_area(QUOTE_CHIP);
    let weather = rect_area(WEATHER_BUTTON);
    let lower = Area {
        x: 716,
        y: 964,
        w: 1120,
        h: 424,
    };
    let meteogram = rect_area(METEOGRAM_CHIP);
    let plan = refresh_plan(
        &[quote, weather, meteogram, lower],
        &counters(0),
        RefreshReason::ViewChange,
        noon(),
        2,
    );
    let chips = Area {
        x: 1220,
        y: 7,
        w: 440,
        h: 96,
    };
    assert_eq!(
        plan.steps.iter().map(|s| s.area).collect::<Vec<_>>(),
        vec![chips, lower]
    );
}

#[test]
fn timer_with_damage_is_a_partial_gc16() {
    let plan = refresh_plan(&[A], &counters(0), RefreshReason::Timer, noon(), 2);
    assert_eq!(modes(&plan), vec![RefreshMode::Gc16]);
}

fn full_gc16() -> Vec<Step> {
    vec![Step {
        area: Area::FULL,
        mode: RefreshMode::Gc16,
    }]
}

#[test]
fn the_5th_view_change_tap_stays_partial_and_a_full_is_due() {
    let at_3 = refresh_plan(&[A], &counters(3), RefreshReason::ViewChange, noon(), 2);
    assert_eq!(modes(&at_3), vec![RefreshMode::Gc16], "the 4th is partial");
    assert_eq!(at_3.counters.partials, 4);
    assert!(!full_due(&at_3.counters));
    let at_4 = refresh_plan(&[A], &counters(4), RefreshReason::ViewChange, noon(), 2);
    assert_eq!(
        at_4.steps,
        vec![Step {
            area: A,
            mode: RefreshMode::Gc16
        }],
        "the 5th tap is partial"
    );
    assert_eq!(at_4.counters.partials, FULL_EVERY);
    assert!(full_due(&at_4.counters), "a full GC16 is scheduled");
    let press = refresh_plan(&[A], &counters(5), RefreshReason::Press, noon(), 2);
    assert_eq!(modes(&press), vec![RefreshMode::Du]);
}

#[test]
fn the_deferred_full_runs_when_the_device_is_idle() {
    let due = counters(FULL_EVERY);
    assert_eq!(idle_full_plan(&due, IDLE_FULL_MS - 1).steps, Vec::new());
    let idle = idle_full_plan(&due, IDLE_FULL_MS);
    assert_eq!(idle.steps, full_gc16());
    assert_eq!(
        idle.counters,
        RefreshCounters { partials: 0, ..due },
        "same frame, counter reset"
    );
    let not_due = idle_full_plan(&counters(FULL_EVERY - 1), u64::MAX);
    assert_eq!(not_due.steps, Vec::new());
    assert_eq!(not_due.counters, counters(FULL_EVERY - 1));
}

/// #319: the idle full clears the dot first. At the hard limit that partial is the full, so
/// no second full follows.
#[test]
fn a_dot_clear_at_the_limit_is_the_idle_full() {
    let dot = rect_area(crate::layout::ACTIVITY_DOT);
    let due = counters(FULL_LIMIT - 1);
    assert_eq!(idle_full_plan(&due, IDLE_FULL_MS).steps, full_gc16());
    let clear = refresh_plan(&[dot], &due, RefreshReason::Press, noon(), 2);
    assert_eq!(clear.steps, full_gc16());
    assert_eq!(
        idle_full_plan(&clear.counters, IDLE_FULL_MS).steps,
        Vec::new()
    );
}

#[test]
fn the_idle_full_waits_for_the_restore_of_a_pressed_control() {
    assert!(IDLE_FULL_MS > u64::from(crate::input::INVERT_MS));
}

#[test]
fn taps_without_idle_time_get_a_full_at_the_hard_limit() {
    let below = refresh_plan(
        &[A],
        &counters(FULL_LIMIT - 2),
        RefreshReason::ViewChange,
        noon(),
        2,
    );
    assert_eq!(modes(&below), vec![RefreshMode::Gc16]);
    assert_eq!(below.counters.partials, FULL_LIMIT - 1);
    let at = refresh_plan(
        &[A],
        &counters(FULL_LIMIT - 1),
        RefreshReason::ViewChange,
        noon(),
        2,
    );
    assert_eq!(at.steps, full_gc16());
    assert_eq!(at.counters.partials, 0);
    const { assert!(FULL_LIMIT > FULL_EVERY) };
}

#[test]
fn v6_reasons_are_full_gc16_even_without_damage() {
    for reason in [
        RefreshReason::LeavePaymentList,
        RefreshReason::IdleReturn,
        RefreshReason::NewQr,
    ] {
        let plan = refresh_plan(&[], &counters(1), reason, noon(), 2);
        assert_eq!(modes(&plan), vec![RefreshMode::Gc16], "{reason:?}");
        assert_eq!(plan.counters.partials, 0);
    }
}

#[test]
fn only_a_changed_qr_is_new() {
    assert!(is_new_qr(None, 7));
    assert!(is_new_qr(Some(6), 7));
    assert!(!is_new_qr(Some(7), 7));
}

#[test]
fn new_data_and_month_change_and_boot_are_full_gc16() {
    for reason in [
        RefreshReason::NewData,
        RefreshReason::MonthChange,
        RefreshReason::Boot,
    ] {
        let plan = refresh_plan(&[A], &counters(4), reason, noon(), 2);
        assert_eq!(
            plan.steps,
            vec![Step {
                area: Area::FULL,
                mode: RefreshMode::Gc16
            }],
            "{reason:?}"
        );
        assert_eq!(plan.counters.partials, 0);
        assert_eq!(plan.counters.shown_hash, Some(2));
    }
}

#[test]
fn first_refresh_after_3_on_a_new_day_is_init_then_full() {
    let yesterday = RefreshCounters {
        last_init_day: Some(Date { day: 9, ..TODAY }),
        ..counters(2)
    };
    let plan = refresh_plan(&[A], &yesterday, RefreshReason::Press, at(TODAY, 3, 0), 2);
    assert_eq!(
        plan.steps,
        vec![
            Step {
                area: Area::FULL,
                mode: RefreshMode::Init
            },
            Step {
                area: Area::FULL,
                mode: RefreshMode::Gc16
            }
        ]
    );
    assert_eq!(
        plan.counters,
        RefreshCounters {
            partials: 0,
            last_init_day: Some(TODAY),
            shown_hash: Some(2)
        }
    );
    let again = refresh_plan(
        &[A],
        &plan.counters,
        RefreshReason::Press,
        at(TODAY, 3, 1),
        3,
    );
    assert_eq!(
        modes(&again),
        vec![RefreshMode::Du],
        "only the first refresh of the day"
    );
}

#[test]
fn no_init_at_2_59() {
    let yesterday = RefreshCounters {
        last_init_day: Some(Date { day: 9, ..TODAY }),
        ..counters(2)
    };
    let plan = refresh_plan(
        &[A],
        &yesterday,
        RefreshReason::ViewChange,
        at(TODAY, 2, 59),
        2,
    );
    assert_eq!(modes(&plan), vec![RefreshMode::Gc16]);
    assert_eq!(plan.counters.last_init_day, yesterday.last_init_day);
}

#[test]
fn day_change_at_midnight_waits_for_3() {
    let late = RefreshCounters {
        last_init_day: Some(Date { day: 9, ..TODAY }),
        ..counters(0)
    };
    let midnight = refresh_plan(&[A], &late, RefreshReason::Timer, at(TODAY, 0, 0), 2);
    assert_eq!(modes(&midnight), vec![RefreshMode::Gc16]);
    let three = refresh_plan(
        &[A],
        &midnight.counters,
        RefreshReason::Timer,
        at(TODAY, 3, 0),
        3,
    );
    assert_eq!(modes(&three), vec![RefreshMode::Init, RefreshMode::Gc16]);
    let month_end = RefreshCounters {
        last_init_day: Some(Date {
            year: 2026,
            month: 10,
            day: 31,
        }),
        ..counters(0)
    };
    let first = refresh_plan(
        &[A],
        &month_end,
        RefreshReason::Timer,
        at(Date { day: 1, ..TODAY }, 7, 0),
        3,
    );
    assert_eq!(
        modes(&first),
        vec![RefreshMode::Init, RefreshMode::Gc16],
        "day order across months"
    );
}

#[test]
fn cold_boot_counters_get_init_after_3() {
    let plan = refresh_plan(
        &[],
        &RefreshCounters::default(),
        RefreshReason::Boot,
        noon(),
        2,
    );
    assert_eq!(modes(&plan), vec![RefreshMode::Init, RefreshMode::Gc16]);
    let night = refresh_plan(
        &[],
        &RefreshCounters::default(),
        RefreshReason::Boot,
        at(TODAY, 1, 0),
        2,
    );
    assert_eq!(modes(&night), vec![RefreshMode::Gc16]);
    assert_eq!(night.counters.last_init_day, None);
}

#[test]
fn same_state_hash_is_no_refresh() {
    for reason in [
        RefreshReason::Press,
        RefreshReason::NewData,
        RefreshReason::Boot,
    ] {
        let plan = refresh_plan(&[A], &counters(9), reason, noon(), 1);
        assert_eq!(plan.steps, Vec::new(), "{reason:?}");
        assert_eq!(plan.counters, counters(9));
    }
}

#[test]
fn no_damage_is_no_refresh() {
    let plan = refresh_plan(&[], &counters(2), RefreshReason::ViewChange, noon(), 2);
    assert_eq!(plan.steps, Vec::new());
    assert_eq!(
        plan.counters,
        counters(2),
        "frame not shown, counters unchanged"
    );
}

fn reason() -> impl Strategy<Value = RefreshReason> {
    prop_oneof![
        Just(RefreshReason::Press),
        Just(RefreshReason::ViewChange),
        Just(RefreshReason::Timer),
        Just(RefreshReason::NewData),
        Just(RefreshReason::MonthChange),
        Just(RefreshReason::Boot),
        Just(RefreshReason::LeavePaymentList),
        Just(RefreshReason::IdleReturn),
        Just(RefreshReason::NewQr),
    ]
}

proptest! {
    #[test]
    fn a_full_gc16_limits_every_run_of_partials(
        events in proptest::collection::vec(
            (reason(), any::<bool>(), 0u8..24, any::<bool>(), any::<bool>()), 1..200)
    ) {
        let mut c = RefreshCounters::default();
        let mut run = 0u32;
        let mut hash = 0u64;
        let mut day = 1u8;
        for (reason, has_damage, hour, next_day, idle) in events {
            if next_day && day < 28 {
                day += 1;
            }
            hash += 1;
            let damage = if has_damage { vec![A] } else { Vec::new() };
            let now = at(Date { day, ..TODAY }, hour, 0);
            let plan = refresh_plan(&damage, &c, reason, now, hash);
            let quiet = if idle { IDLE_FULL_MS } else { 0 };
            let idle_plan = idle_full_plan(&plan.counters, quiet);
            for s in plan.steps.iter().chain(&idle_plan.steps) {
                match s.mode {
                    RefreshMode::Gc16 if s.area == Area::FULL => run = 0,
                    RefreshMode::Init => {}
                    RefreshMode::Du | RefreshMode::Gl16 | RefreshMode::Gc16 => run += 1,
                }
            }
            prop_assert!(run < u32::from(FULL_LIMIT), "run {run}");
            if idle {
                prop_assert!(run < u32::from(FULL_EVERY), "idle run {run}");
            }
            prop_assert_eq!(u32::from(idle_plan.counters.partials), run);
            c = idle_plan.counters;
        }
    }
}

#[test]
fn a_new_qr_makes_a_partial_refresh_full() {
    let mut last = None;
    let first = qr_reason(&mut last, Some(7), RefreshReason::ViewChange);
    assert_eq!(first, RefreshReason::NewQr);
    assert_eq!(last, Some(7));
    let same = qr_reason(&mut last, Some(7), RefreshReason::ViewChange);
    assert_eq!(same, RefreshReason::ViewChange);
    let other = qr_reason(&mut last, Some(8), RefreshReason::Timer);
    assert_eq!(other, RefreshReason::NewQr);
    let press = qr_reason(&mut last, Some(9), RefreshReason::Press);
    assert_eq!(press, RefreshReason::NewQr);
}

#[test]
fn qr_reason_keeps_full_reasons_and_forgets_a_hidden_qr() {
    let mut last = Some(7);
    let idle = qr_reason(&mut last, Some(8), RefreshReason::IdleReturn);
    assert_eq!(idle, RefreshReason::IdleReturn);
    let leave = qr_reason(&mut last, None, RefreshReason::LeavePaymentList);
    assert_eq!(leave, RefreshReason::LeavePaymentList);
    assert_eq!(last, None);
    let again = qr_reason(&mut last, Some(8), RefreshReason::ViewChange);
    assert_eq!(again, RefreshReason::NewQr);
}

fn px(x: u16, y: u16, w: u16, h: u16) -> Area {
    Area { x, y, w, h }
}

#[test]
fn display_steps_give_one_rectangle_for_the_areas_of_a_tap() {
    let loads = [
        px(1340, 7, 320, 96),
        px(716, 964, 1120, 4),
        px(1144, 1000, 264, 41),
        px(716, 1079, 1120, 293),
    ];
    let steps: Vec<Step> = loads.iter().map(|a| step(*a, RefreshMode::Gc16)).collect();
    let shown = display_steps(&steps);
    assert_eq!(shown, [step(px(716, 7, 1120, 1365), RefreshMode::Gc16)]);
    let one = shown[0].area;
    assert!(one.x.is_multiple_of(4) && one.w.is_multiple_of(4));
    assert!(loads.iter().all(|a| contains_area(one, *a)));
}

#[test]
fn display_steps_keep_one_step_and_split_by_waveform() {
    assert_eq!(display_steps(&[]), Vec::<Step>::new());
    let single = [step(px(8, 8, 16, 16), RefreshMode::Du)];
    assert_eq!(display_steps(&single), single);
    let mixed = [
        step(px(0, 0, 8, 8), RefreshMode::Du),
        step(px(100, 100, 40, 20), RefreshMode::Gc16),
        step(px(40, 4, 8, 8), RefreshMode::Du),
        step(px(60, 300, 100, 10), RefreshMode::Gc16),
    ];
    assert_eq!(
        display_steps(&mixed),
        [
            step(px(0, 0, 48, 12), RefreshMode::Du),
            step(px(60, 100, 100, 210), RefreshMode::Gc16),
        ]
    );
}

fn tap(first: &[Area], rest: &[Area], c: &RefreshCounters, reason: RefreshReason) -> RefreshPlan {
    tap_plan(first, rest, c, reason, noon(), 2)
}

#[test]
fn tap_plan_draws_the_tapped_area_first_with_du() {
    let plan = tap(&[A], &[B], &counters(0), RefreshReason::ViewChange);
    assert_eq!(
        plan.steps,
        vec![step(A, RefreshMode::Du), step(B, RefreshMode::Gc16)]
    );
    assert_eq!(plan.counters.partials, 1);
    assert_eq!(plan.counters.shown_hash, Some(2));
}

#[test]
fn tap_plan_does_not_draw_a_contained_area_twice() {
    let inner = Area {
        x: 12,
        y: 20,
        w: 8,
        h: 8,
    };
    let plan = tap(&[A], &[inner, B], &counters(0), RefreshReason::ViewChange);
    assert_eq!(
        plan.steps,
        vec![step(A, RefreshMode::Du), step(B, RefreshMode::Gc16)]
    );
}

#[test]
fn tap_plan_without_other_damage_is_one_du_step() {
    let plan = tap(&[A], &[], &counters(0), RefreshReason::ViewChange);
    assert_eq!(plan.steps, vec![step(A, RefreshMode::Du)]);
}

#[test]
fn tap_plan_without_first_follows_refresh_plan() {
    let plan = tap(&[], &[B], &counters(0), RefreshReason::ViewChange);
    assert_eq!(plan.steps, vec![step(B, RefreshMode::Gc16)]);
}

#[test]
fn tap_plan_without_first_is_refresh_plan_for_full_and_unchanged_frames() {
    let cases = [
        (counters(0), RefreshReason::LeavePaymentList, 2),
        (counters(FULL_LIMIT - 1), RefreshReason::ViewChange, 2),
        (counters(0), RefreshReason::Press, 2),
        (counters(0), RefreshReason::ViewChange, 1),
    ];
    for (c, reason, hash) in cases {
        assert_eq!(
            tap_plan(&[], &[B], &c, reason, noon(), hash),
            refresh_plan(&[B], &c, reason, noon(), hash),
            "{reason:?}"
        );
    }
}

#[test]
fn tap_plan_draws_the_tapped_area_before_the_full_refresh_of_the_limit() {
    let plan = tap(
        &[A],
        &[B],
        &counters(FULL_LIMIT - 1),
        RefreshReason::ViewChange,
    );
    let mut steps = vec![step(A, RefreshMode::Du)];
    steps.extend(full_gc16());
    assert_eq!(plan.steps, steps);
    assert_eq!(plan.counters.partials, 0);
}

#[test]
fn tap_plan_draws_the_tapped_area_before_a_full_reason() {
    for reason in [RefreshReason::LeavePaymentList, RefreshReason::NewQr] {
        let plan = tap(&[A], &[B], &counters(0), reason);
        let mut steps = vec![step(A, RefreshMode::Du)];
        steps.extend(full_gc16());
        assert_eq!(plan.steps, steps, "{reason:?}");
    }
}

#[test]
fn tap_plan_draws_the_tapped_area_before_the_daily_init() {
    let yesterday = RefreshCounters {
        last_init_day: Some(Date { day: 9, ..TODAY }),
        ..counters(0)
    };
    let plan = tap_plan(
        &[A],
        &[B],
        &yesterday,
        RefreshReason::ViewChange,
        at(TODAY, 3, 0),
        2,
    );
    assert_eq!(
        modes(&plan),
        vec![RefreshMode::Du, RefreshMode::Init, RefreshMode::Gc16]
    );
    assert_eq!(plan.steps.first().map(|s| s.area), Some(A));
}

#[test]
fn tap_plan_of_a_press_draws_the_tapped_area_first() {
    let plan = tap(&[B], &[A], &counters(0), RefreshReason::Press);
    assert_eq!(
        plan.steps,
        vec![step(B, RefreshMode::Du), step(A, RefreshMode::Du)]
    );
}

#[test]
fn tap_plan_skips_an_unchanged_frame() {
    let plan = tap_plan(
        &[A],
        &[B],
        &counters(0),
        RefreshReason::ViewChange,
        noon(),
        1,
    );
    assert_eq!(plan.steps.len(), 0);
}
