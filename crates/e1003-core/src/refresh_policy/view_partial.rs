//! Partial refresh steps for a view change (issue 205): GC16 lower widget, joined chips.

use alloc::vec::Vec;

use crate::framebuffer::Area;
use crate::layout::{self, QUOTE_CHIP, WEATHER_BUTTON};

use super::{RefreshMode, Step};

/// Top row of the lower widget on a normal day (below the day list).
const LOWER_Y_MIN: u16 = 964;
const _: () = assert!(layout::LIST_TOP + layout::LIST_NORMAL_H == 964);
const _: () = assert!(layout::RIGHT_X == 716);

/// The bounding box of both status-bar view chips.
#[must_use]
pub fn status_chip_strip() -> Area {
    let x = u16::try_from(QUOTE_CHIP.x).unwrap_or(0);
    let y = u16::try_from(QUOTE_CHIP.y).unwrap_or(0);
    let right = WEATHER_BUTTON.x + WEATHER_BUTTON.w;
    let w = u16::try_from(right - QUOTE_CHIP.x).unwrap_or(0);
    let h = u16::try_from(QUOTE_CHIP.h).unwrap_or(0);
    Area { x, y, w, h }
}

/// True when the area is one of the status-bar view chips.
#[must_use]
pub fn is_chip_area(a: Area) -> bool {
    overlaps(a, status_chip_strip())
}

/// True when the area is in the lower widget of the right column.
#[must_use]
pub fn is_lower_widget_area(a: Area) -> bool {
    a.y >= LOWER_Y_MIN && a.x >= 716
}

/// Plans partial steps for [`super::RefreshReason::ViewChange`].
#[must_use]
pub fn view_change_steps(damage: &[Area]) -> Vec<Step> {
    let mut chips = Vec::new();
    let mut lowers = Vec::new();
    let mut rest = Vec::new();
    for &a in damage {
        if is_chip_area(a) {
            chips.push(a);
        } else if is_lower_widget_area(a) {
            lowers.push(a);
        } else {
            rest.push(a);
        }
    }
    let mut steps = Vec::new();
    if let Some(a) = union_areas(&chips) {
        steps.push(Step {
            area: a,
            mode: RefreshMode::Gl16,
        });
    }
    for a in rest {
        steps.push(Step {
            area: a,
            mode: RefreshMode::Gl16,
        });
    }
    if let Some(a) = union_areas(&lowers) {
        steps.push(Step {
            area: a,
            mode: RefreshMode::Gc16,
        });
    }
    steps
}

fn overlaps(a: Area, b: Area) -> bool {
    let ax1 = usize::from(a.x) + usize::from(a.w);
    let ay1 = usize::from(a.y) + usize::from(a.h);
    let bx1 = usize::from(b.x) + usize::from(b.w);
    let by1 = usize::from(b.y) + usize::from(b.h);
    usize::from(a.x) < bx1
        && ax1 > usize::from(b.x)
        && usize::from(a.y) < by1
        && ay1 > usize::from(b.y)
}

fn union_areas(areas: &[Area]) -> Option<Area> {
    let first = areas.first()?;
    let mut x0 = first.x;
    let mut y0 = first.y;
    let mut x1 = usize::from(first.x) + usize::from(first.w);
    let mut y1 = usize::from(first.y) + usize::from(first.h);
    for a in areas.iter().skip(1) {
        x0 = x0.min(a.x);
        y0 = y0.min(a.y);
        x1 = x1.max(usize::from(a.x) + usize::from(a.w));
        y1 = y1.max(usize::from(a.y) + usize::from(a.h));
    }
    let w = u16::try_from(x1.saturating_sub(usize::from(x0))).ok()?;
    let h = u16::try_from(y1.saturating_sub(usize::from(y0))).ok()?;
    Some(Area { x: x0, y: y0, w, h })
}
