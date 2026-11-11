use alloc::vec;

use crate::framebuffer::Area;
use crate::refresh_policy::{LocalTime, refresh_plan};
use crate::refresh_policy::{RefreshCounters, RefreshMode, RefreshPlan, RefreshReason, Step};

use super::*;

const TODAY: crate::contract::Date = crate::contract::Date {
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

fn noon() -> LocalTime {
    LocalTime {
        date: TODAY,
        hour: 12,
        minute: 0,
    }
}

fn counters(partials: u8) -> RefreshCounters {
    RefreshCounters {
        partials,
        last_init_day: Some(TODAY),
        shown_hash: Some(1),
    }
}

#[test]
fn empty_plan_skips_the_panel() {
    let plan = refresh_plan(&[], &counters(0), RefreshReason::ViewChange, noon(), 1);
    assert_eq!(plan.steps.len(), 0);
    assert_eq!(panel_start(&plan, false), PanelStart::Skip);
    assert_eq!(panel_start(&plan, true), PanelStart::Skip);
}

#[test]
fn tap_plan_is_one_du_step() {
    let plan = refresh_plan(&[A], &counters(0), RefreshReason::Press, noon(), 2);
    assert_eq!(
        plan.steps,
        vec![Step {
            area: A,
            mode: RefreshMode::Du
        }]
    );
    assert_eq!(panel_start(&plan, true), PanelStart::Wake);
}

#[test]
fn first_refresh_needs_a_cold_start() {
    let plan = RefreshPlan {
        steps: vec![Step {
            area: Area::FULL,
            mode: RefreshMode::Gc16,
        }],
        counters: counters(0),
    };
    assert_eq!(panel_start(&plan, false), PanelStart::Cold);
    assert_eq!(panel_start(&plan, true), PanelStart::Wake);
}
