//! Geometry and scales of the meteogram. All values are integer pixels in frame coordinates.

use crate::contract::HourlyEntry;
use crate::layout::Rect;
use crate::slot::SLOT;

/// Margin between the slot edge and the chart.
pub const MARGIN: i32 = 24;
/// Space left of the plot for the min and max labels (spec 6.14).
pub const LEFT: i32 = 100;
/// Weather icon size in the slot (issue 218: larger than the 48 px of spec 6.14).
pub const ICON: u16 = 64;
/// Top of the icon row, measured from the top of the slot.
pub const ICON_TOP: i32 = 16;
/// Smallest space between two weather icons.
pub const ICON_GAP: i32 = 16;
/// Top of the plot, measured from the top of the slot: below the icon row and a 12 px gap.
pub const TOP: i32 = ICON_TOP + ICON as i32 + 12;
/// Space below the hour labels.
pub const BOTTOM: i32 = 24;
/// Room under the plot for the hour ticks and the hour labels.
pub const HOUR_ROOM: i32 = 72;
/// Height of the plot on a normal slot.
pub const PLOT_H: i32 = 300;
/// Space between the plot top and the full precipitation bar.
pub const PAD: i32 = 6;
/// Space between the plot edge and the temperature line: room for the max label above the
/// highest point and for the min label below the lowest point (issue 218).
pub const LINE_PAD: i32 = 52;
/// Smallest plot height: the two label rooms and 48 px for the line.
pub const MIN_PLOT_H: i32 = 2 * LINE_PAD + 48;
/// Widest hour cell.
pub const MAX_CELL: i32 = 40;
/// Precipitation at full bar height in hundredths of a millimetre (spec 6.14: 2 mm/h).
pub const PRECIP_FULL: u16 = 200;
/// Fewest entries between two weather icons.
pub const ICON_STEP: usize = 3;
/// Hours between two hour labels.
pub const LABEL_HOURS: u8 = 6;

/// The plot rectangle on a normal slot: the baseline is its bottom edge.
/// Default plot for tests that used `PLOT`.
pub const PLOT: Rect = Rect::new(
    SLOT.x + MARGIN + LEFT,
    SLOT.y + TOP,
    SLOT.w - 2 * MARGIN - LEFT,
    PLOT_H,
);

/// Plot inside `area`, scaled down when the slot is shorter.
#[must_use]
pub fn plot_in(area: Rect) -> Rect {
    let plot_h = (area.h - TOP - HOUR_ROOM - BOTTOM).clamp(MIN_PLOT_H, PLOT_H);
    Rect::new(
        area.x + MARGIN + LEFT,
        area.y + TOP,
        area.w - 2 * MARGIN - LEFT,
        plot_h,
    )
}

/// Lowest and highest temperature in tenths of a degree. A flat series gets one degree on
/// each side, so the scale never has zero height.
#[must_use]
pub fn temp_range(hours: &[HourlyEntry]) -> (i16, i16) {
    let lo = hours.iter().map(|h| h.temp_tenths).min().unwrap_or(0);
    let hi = hours.iter().map(|h| h.temp_tenths).max().unwrap_or(0);
    if lo == hi {
        (lo.saturating_sub(10), hi.saturating_add(10))
    } else {
        (lo, hi)
    }
}

/// Precipitation at full bar height: 2 mm, or the largest value when it is more.
#[must_use]
pub fn precip_full(hours: &[HourlyEntry]) -> u16 {
    let top = hours.iter().map(|h| h.precip_hundredths).max().unwrap_or(0);
    top.max(PRECIP_FULL)
}

/// Row of a temperature. The lowest value is [`LINE_PAD`] above the baseline, the highest
/// value is [`LINE_PAD`] below the plot top.
#[must_use]
pub fn temp_y(temp: i16, range: (i16, i16), plot: Rect) -> i32 {
    let (lo, hi) = range;
    let span = i32::from(hi) - i32::from(lo);
    let height = plot.h - 2 * LINE_PAD;
    let up = (i32::from(temp) - i32::from(lo)).clamp(0, span.max(1)) * height / span.max(1);
    plot.y + plot.h - LINE_PAD - up
}

/// Height of a precipitation bar in px.
#[must_use]
pub fn bar_height(precip: u16, full: u16, plot: Rect) -> i32 {
    let value = i32::from(precip.min(full));
    value * (plot.h - PAD) / i32::from(full.max(1))
}

/// Width of one hour cell for `count` entries.
#[must_use]
pub fn cell_width(count: usize, plot: Rect) -> i32 {
    let count = i32::try_from(count.max(1)).unwrap_or(i32::MAX);
    (plot.w / count).clamp(1, MAX_CELL)
}

/// Column of the centre of entry `index`.
#[must_use]
pub fn centre_x(index: usize, count: usize, plot: Rect) -> i32 {
    let cell = cell_width(count, plot);
    let index = i32::try_from(index).unwrap_or(0);
    plot.x + index * cell + cell / 2
}

/// Whole degrees of a value in tenths, half away from zero.
#[must_use]
pub fn whole_degrees(tenths: i16) -> i16 {
    let t = i32::from(tenths);
    let half = if t < 0 { -5 } else { 5 };
    i16::try_from((t + half) / 10).unwrap_or(0)
}

/// Number of `unit` steps that cover `need` px: at least one.
fn steps(need: i32, unit: i32) -> usize {
    let n = (need + unit.max(1) - 1) / unit.max(1);
    usize::try_from(n.max(1)).unwrap_or(1)
}

/// Entries between two weather icons: at least [`ICON_STEP`], more when the icons with
/// [`ICON_GAP`] are wider than [`ICON_STEP`] cells.
#[must_use]
pub fn icon_step(count: usize, plot: Rect) -> usize {
    steps(i32::from(ICON) + ICON_GAP, cell_width(count, plot)).max(ICON_STEP)
}

/// Entries between two hour labels: [`LABEL_HOURS`], or a multiple of it when a label of
/// `need` px (text and gap) is wider than [`LABEL_HOURS`] cells.
#[must_use]
pub fn label_step(count: usize, plot: Rect, need: i32) -> usize {
    let hours = usize::from(LABEL_HOURS);
    let unit = cell_width(count, plot) * i32::from(LABEL_HOURS);
    steps(need, unit) * hours
}
