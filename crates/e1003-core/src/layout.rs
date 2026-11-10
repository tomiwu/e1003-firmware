//! Fixed screen geometry in px (UI spec v6.0, section 3). Rectangles are `(x, y, w, h)`.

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

    /// The centre point.
    #[must_use]
    pub const fn centre(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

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
/// Corner radius of the buttons.
pub const BUTTON_RADIUS: u16 = 8;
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
