//! Fixed screen geometry in px (UI spec v6.0, section 3). Rectangles are `(x, y, w, h)`.

use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::primitives::Rectangle;

/// A rectangle on the screen: x, y, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    /// A rectangle.
    #[must_use]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// True when the point is inside (left and top edges inclusive).
    #[must_use]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// The same rectangle as an `embedded-graphics` rectangle. Negative sizes become 0.
    #[must_use]
    pub fn rectangle(self) -> Rectangle {
        let size = Size::new(
            u32::try_from(self.w).unwrap_or(0),
            u32::try_from(self.h).unwrap_or(0),
        );
        Rectangle::new(Point::new(self.x, self.y), size)
    }

    /// The centre point.
    #[must_use]
    pub const fn centre(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Activity dot square (spec 6.15): disc of 14 px at (8, 8).
pub const ACTIVITY_DOT: Rect = Rect::new(8, 8, 14, 14);
/// Meteogram view chip (#194, variant B): 64 px curve with 16 px padding, right of the
/// weather chip and left of the battery group, so chips and battery keep a 24 px gap (#170).
pub const METEOGRAM_CHIP: Rect = Rect::new(1564, 7, 96, 96);
/// Weather view chip in the top bar (spec 3.1, #191): picture 64 + temperature, centred.
/// It opens the clothes view (#194).
pub const WEATHER_BUTTON: Rect = Rect::new(1340, 7, 200, 96);
/// Quote view chip (#191): 64 px marks with 16 px padding, left of the weather chip.
/// X is a multiple of 4 so partial refresh copies the full chip.
pub const QUOTE_CHIP: Rect = Rect::new(1220, 7, 96, 96);
/// "Previous month" button.
pub const MONTH_PREV: Rect = Rect::new(28, 134, 88, 88);
/// "Next month" button.
pub const MONTH_NEXT: Rect = Rect::new(564, 134, 88, 88);
/// Month title box (text centred).
pub const MONTH_TITLE: Rect = Rect::new(116, 134, 448, 88);
/// Weekday header row.
pub const WEEKDAYS: Rect = Rect::new(28, 260, 623, 60);
/// Top-left corner of the day grid.
pub const GRID_X: i32 = 28;
/// Top of the day grid.
pub const GRID_Y: i32 = 320;
/// Day cell width.
pub const CELL_W: i32 = 89;
/// Day cell height.
pub const CELL_H: i32 = 152;
/// "Today" button.
pub const TODAY_BUTTON: Rect = Rect::new(28, 1284, 624, 96);
/// Frame line of the buttons.
pub const BUTTON_LINE: u16 = 4;
/// Corner radius of the month nav buttons.
pub const BUTTON_RADIUS: u16 = 8;
/// Corner radius of the under-grid "Dziś" button (sharp rectangle, `ESPHome` e05291c).
pub const TODAY_BUTTON_RADIUS: u16 = 0;
/// Diameter of the today disc and the selected ring.
pub const DAY_MARK_D: u16 = 88;
/// Line width of the selected ring.
pub const SELECTED_LINE: u16 = 6;
/// Size of the chevrons in the month buttons.
pub const CHEVRON: u16 = 48;

// The grid (6 rows at most) fits the left column and ends above the "today" button.
const _: () = assert!(GRID_X + 7 * CELL_W == 651);
const _: () = assert!(GRID_Y + 6 * CELL_H == 1232);
const _: () = assert!(TODAY_BUTTON.y > GRID_Y + 6 * CELL_H);

/// Left edge of the right column.
pub const RIGHT_X: i32 = 716;
/// Width of the right column.
pub const RIGHT_W: i32 = 1120;
/// Top of the day list rows when today is shown.
pub const LIST_TOP: i32 = 116;
/// Height of the right-column stack (day list plus lower widget).
pub const RIGHT_STACK_H: i32 = 1272;
/// Day-list height on a normal day (2/3 of the stack).
pub const LIST_NORMAL_H: i32 = 848;
/// Lower-widget height on a normal day (1/3 of the stack, includes the 4 px line).
pub const LOWER_NORMAL_H: i32 = 424;
/// Day-list height on a dense day (3/4 of the stack).
pub const LIST_DENSE_H: i32 = 954;
/// Lower-widget height on a dense day (1/4 of the stack, includes the 4 px line).
pub const LOWER_DENSE_H: i32 = 318;
/// At this many events on the day, the layout uses the dense 3/4 + 1/4 split.
pub const DENSE_SPLIT_EVENT_THRESHOLD: usize = 9;
/// Bottom of the day list on a normal day: the top of the lower widget.
pub const LIST_BOTTOM: i32 = LIST_TOP + LIST_NORMAL_H;

const _: () = assert!(LIST_NORMAL_H + LOWER_NORMAL_H == RIGHT_STACK_H);
const _: () = assert!(LIST_DENSE_H + LOWER_DENSE_H == RIGHT_STACK_H);
const _: () = assert!(LIST_TOP + RIGHT_STACK_H == 1388);

/// Which fraction of the right column the day list uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightColumnSplit {
    /// Events 2/3, lower widget 1/3.
    Normal,
    /// Events 3/4, lower widget 1/4.
    Dense,
}

impl RightColumnSplit {
    /// Label for logs (`2/3` or `3/4`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "2/3",
            Self::Dense => "3/4",
        }
    }
}

/// Why the right column uses its current split (issue #193).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitReason {
    /// Dense day, lower widget shows the quote.
    DenseQuote,
    /// Dense day, clothes or meteogram is open.
    DenseWeather,
    /// Fewer than [`DENSE_SPLIT_EVENT_THRESHOLD`] events on the day.
    Normal,
}

/// Picks the split reason from the event count and the lower-widget view.
#[must_use]
pub const fn split_reason(event_count: usize, weather_view_open: bool) -> SplitReason {
    if event_count < DENSE_SPLIT_EVENT_THRESHOLD {
        return SplitReason::Normal;
    }
    match right_column_layout(event_count, weather_view_open).split {
        RightColumnSplit::Dense => SplitReason::DenseQuote,
        RightColumnSplit::Normal => SplitReason::DenseWeather,
    }
}

/// Log line for the active split (`split 2/3 (reason dense-weather)`).
#[must_use]
pub const fn split_log_line(reason: SplitReason) -> &'static str {
    match reason {
        SplitReason::DenseQuote => "split 3/4 (reason dense-quote)",
        SplitReason::DenseWeather => "split 2/3 (reason dense-weather)",
        SplitReason::Normal => "split 2/3 (reason normal)",
    }
}

/// The right-column stack (day list and lower widget). Use on a split change so the rule
/// between them is repainted.
pub const RIGHT_COLUMN_STACK: Rect = Rect::new(RIGHT_X, LIST_TOP, RIGHT_W, RIGHT_STACK_H);

/// Rectangles of the day list and the lower widget in the right column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RightColumnLayout {
    /// The day-list region (rows only).
    pub list: Rect,
    /// The lower widget, including the 4 px rule at the top.
    pub lower: Rect,
    /// The active split.
    pub split: RightColumnSplit,
}

/// Picks the 2/3 or 3/4 split from the day's event count and the lower-widget view.
///
/// On a dense day the quote keeps 3/4 + 1/4. Clothes or the meteogram uses 2/3 + 1/3 until
/// the user returns to the quote (issue #193).
#[must_use]
pub const fn right_column_layout(event_count: usize, weather_view_open: bool) -> RightColumnLayout {
    let dense_day = event_count >= DENSE_SPLIT_EVENT_THRESHOLD;
    let use_dense_split = dense_day && !weather_view_open;
    let (list_h, lower_h, split) = if use_dense_split {
        (LIST_DENSE_H, LOWER_DENSE_H, RightColumnSplit::Dense)
    } else {
        (LIST_NORMAL_H, LOWER_NORMAL_H, RightColumnSplit::Normal)
    };
    let list = Rect::new(RIGHT_X, LIST_TOP, RIGHT_W, list_h);
    let lower = Rect::new(RIGHT_X, LIST_TOP + list_h, RIGHT_W, lower_h);
    RightColumnLayout { list, lower, split }
}

/// Quote and payment content below the 4 px line of the lower widget.
#[must_use]
pub const fn slot_content_rect(lower: Rect) -> Rect {
    Rect::new(lower.x, lower.y + 4, lower.w, lower.h - 4)
}
/// Height of the all-day row.
pub const ALL_DAY_H: i32 = 96;
/// Inner horizontal margin of the right column.
pub const MARGIN: i32 = 24;
/// Left edge of the time column.
pub const TIME_X: i32 = RIGHT_X + 110;
/// Advance width of `"00:00"` in the bold start-time font (`TimeStart`, 52 px).
///
/// `"0"` is the widest digit in that font, so `"00:00"` is the widest `HH:MM`.
/// A unit test checks this against `text::measure`. If the font changes, update this value.
pub const TIME_START_WIDEST: i32 = 161;
/// Clear gap between the start time and the title (#114).
pub const TIME_TITLE_GAP: i32 = 16;
/// Left edge of the event title. Fixed for every row: widest start time plus
/// [`TIME_TITLE_GAP`].
pub const TITLE_X: i32 = TIME_X + TIME_START_WIDEST + TIME_TITLE_GAP;
/// Advance width of the widest one-line time `"00:00–00:00"` (#172): the start in
/// `TimeStart` plus `"–00:00"` in `TimeEnd`.
///
/// A unit test checks this against `text::measure`. If a time font changes, update this value.
pub const TIME_INLINE_WIDEST: i32 = 327;
/// Left edge of the event title at a ladder step with one-line times. Fixed for every row of
/// that step: widest one-line time plus [`TIME_TITLE_GAP`].
pub const TITLE_X_INLINE: i32 = TIME_X + TIME_INLINE_WIDEST + TIME_TITLE_GAP;
/// Right end of the event title.
pub const TITLE_RIGHT: i32 = RIGHT_X + RIGHT_W - 16;
/// Side of a badge.
pub const BADGE: i32 = 60;
/// Gap between two person markers in one day-list row (e1003-calendar #154).
pub const BADGE_GAP: i32 = 12;
/// Width taken by one extra person marker: [`BADGE`] plus [`BADGE_GAP`].
pub const BADGE_STEP: i32 = BADGE + BADGE_GAP;
/// Distance between the centres of two page dots (payment list pager).
pub const DOT_STEP: i32 = 36;
/// Diameter of a page dot.
pub const DOT_D: u16 = 16;

#[cfg(test)]
mod tests;
