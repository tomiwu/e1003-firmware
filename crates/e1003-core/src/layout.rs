use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::primitives::Rectangle;

/// A rectangle on the screen: x, y, width, height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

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

    #[must_use]
    pub const fn centre(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

pub const ACTIVITY_DOT: Rect = Rect::new(8, 8, 14, 14);
pub const METEOGRAM_CHIP: Rect = Rect::new(1564, 7, 96, 96);
pub const WEATHER_BUTTON: Rect = Rect::new(1340, 7, 200, 96);
pub const QUOTE_CHIP: Rect = Rect::new(1220, 7, 96, 96);
pub const MONTH_PREV: Rect = Rect::new(28, 134, 88, 88);
pub const MONTH_NEXT: Rect = Rect::new(564, 134, 88, 88);
pub const MONTH_TITLE: Rect = Rect::new(116, 134, 448, 88);
pub const WEEKDAYS: Rect = Rect::new(28, 260, 623, 60);
pub const GRID_X: i32 = 28;
pub const GRID_Y: i32 = 320;
pub const CELL_W: i32 = 89;
pub const CELL_H: i32 = 152;
pub const TODAY_BUTTON: Rect = Rect::new(28, 1284, 624, 96);
pub const BUTTON_LINE: u16 = 4;
pub const BUTTON_RADIUS: u16 = 8;
pub const TODAY_BUTTON_RADIUS: u16 = 0;
pub const DAY_MARK_D: u16 = 88;
pub const SELECTED_LINE: u16 = 6;
pub const CHEVRON: u16 = 48;

const _: () = assert!(GRID_X + 7 * CELL_W == 651);
const _: () = assert!(GRID_Y + 6 * CELL_H == 1232);
const _: () = assert!(TODAY_BUTTON.y > GRID_Y + 6 * CELL_H);

pub const RIGHT_X: i32 = 716;
pub const RIGHT_W: i32 = 1120;
pub const LIST_TOP: i32 = 116;
pub const RIGHT_STACK_H: i32 = 1272;
pub const LIST_NORMAL_H: i32 = 848;
pub const LOWER_NORMAL_H: i32 = 424;
pub const LIST_DENSE_H: i32 = 954;
pub const LOWER_DENSE_H: i32 = 318;
pub const DENSE_SPLIT_EVENT_THRESHOLD: usize = 9;
pub const LIST_BOTTOM: i32 = LIST_TOP + LIST_NORMAL_H;

const _: () = assert!(LIST_NORMAL_H + LOWER_NORMAL_H == RIGHT_STACK_H);
const _: () = assert!(LIST_DENSE_H + LOWER_DENSE_H == RIGHT_STACK_H);
const _: () = assert!(LIST_TOP + RIGHT_STACK_H == 1388);

/// Which fraction of the right column the day list uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightColumnSplit {
    Normal,
    Dense,
}

impl RightColumnSplit {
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
    DenseQuote,
    DenseWeather,
    Normal,
}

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

#[must_use]
pub const fn split_log_line(reason: SplitReason) -> &'static str {
    match reason {
        SplitReason::DenseQuote => "split 3/4 (reason dense-quote)",
        SplitReason::DenseWeather => "split 2/3 (reason dense-weather)",
        SplitReason::Normal => "split 2/3 (reason normal)",
    }
}

pub const RIGHT_COLUMN_STACK: Rect = Rect::new(RIGHT_X, LIST_TOP, RIGHT_W, RIGHT_STACK_H);

/// Rectangles of the day list and the lower widget in the right column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RightColumnLayout {
    pub list: Rect,
    pub lower: Rect,
    pub split: RightColumnSplit,
}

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

#[must_use]
pub const fn slot_content_rect(lower: Rect) -> Rect {
    Rect::new(lower.x, lower.y + 4, lower.w, lower.h - 4)
}
pub const ALL_DAY_H: i32 = 96;
pub const MARGIN: i32 = 24;
pub const TIME_X: i32 = RIGHT_X + 110;
pub const TIME_START_WIDEST: i32 = 161;
pub const TIME_TITLE_GAP: i32 = 16;
pub const TITLE_X: i32 = TIME_X + TIME_START_WIDEST + TIME_TITLE_GAP;
pub const TIME_INLINE_WIDEST: i32 = 327;
pub const TITLE_X_INLINE: i32 = TIME_X + TIME_INLINE_WIDEST + TIME_TITLE_GAP;
pub const TITLE_RIGHT: i32 = RIGHT_X + RIGHT_W - 16;
pub const BADGE: i32 = 60;
pub const BADGE_GAP: i32 = 12;
pub const BADGE_STEP: i32 = BADGE + BADGE_GAP;
pub const DOT_STEP: i32 = 36;
pub const DOT_D: u16 = 16;

#[cfg(test)]
mod tests;
