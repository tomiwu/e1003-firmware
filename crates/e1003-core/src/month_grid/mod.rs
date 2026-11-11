//! The month grid of the left column (UI spec v6.0, sections 3.1 to 3.3).
//!
//! [`MonthGridView`] holds what the grid shows. [`MonthGridView::draw`] paints it and
//! [`MonthGridView::hit`] maps a touch to a [`GridTarget`]. The grid has no event marks
//! (spec 3.2).

#[cfg(test)]
mod tests;

use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::calendar::{
    WEEKDAY_LETTERS, add_days, first_weekday, month_name, week_rows, week_start,
};
use crate::contract::{Date, Month};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self as l, Rect};
use crate::text::{self, Align, FontId};

/// Grey of secondary text (weekday letters).
const SECONDARY: Gray4 = Gray4::new(5);
/// Grey of weekend day numbers (spec 3.2, open question O2).
const WEEKEND: Gray4 = Gray4::new(6);

/// What a touch on the month grid hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridTarget {
    /// "Previous month" button.
    PrevMonth,
    /// "Next month" button.
    NextMonth,
    /// A day of the shown month.
    Day(Date),
    /// The "today" button. It is a target only when it shows.
    Today,
}

/// The month grid content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthGridView {
    /// Shown month.
    pub month: Month,
    /// Today (local date). Marked only when it is in the shown month.
    pub today: Date,
    /// Selected day. Marked with a ring when it is in the shown month and not today.
    pub selected: Date,
    /// Draw and accept the "previous month" button.
    pub has_prev: bool,
    /// Draw and accept the "next month" button.
    pub has_next: bool,
    /// When set, the grid shows one week row for this anchor day (collapsed payment mode).
    pub week_of: Option<Date>,
}

impl MonthGridView {
    /// A view of `month` with both month buttons active.
    #[must_use]
    pub fn new(month: Month, today: Date, selected: Date) -> Self {
        Self {
            month,
            today,
            selected,
            has_prev: true,
            has_next: true,
            week_of: None,
        }
    }

    /// One week row (mockup B) anchored on the week that contains `day`.
    #[must_use]
    pub const fn with_week_of(mut self, day: Date) -> Self {
        self.week_of = Some(day);
        self
    }

    /// Paints the grid on the frame. Pixels outside the grid parts are not touched; the
    /// caller clears the frame first.
    pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        self.draw_header(fb);
        draw_weekdays(fb);
        if let Some(anchor) = self.week_of {
            self.draw_week_row(fb, anchor);
        } else {
            for day in 1..=self.month.days() {
                self.draw_day(fb, day);
            }
        }
        self.draw_today_button(fb);
    }

    fn draw_header<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let buttons = [
            (self.has_prev, l::MONTH_PREV, Icon::Prev),
            (self.has_next, l::MONTH_NEXT, Icon::Next),
        ];
        for (shown, area, chevron) in buttons {
            if shown {
                nav_button(fb, area, chevron);
            }
        }
        let (cx, cy) = l::MONTH_TITLE.centre();
        let title = month_name(self.month);
        text::draw_text(
            fb,
            FontId::MonthTitle,
            Point::new(cx, text::centre_baseline(FontId::MonthTitle, cy)),
            Align::Center,
            Gray4::BLACK,
            title,
        );
    }

    fn draw_week_row<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>, anchor: Date) {
        let monday = week_start(anchor);
        for col in 0..7i32 {
            let date = add_days(monday, col);
            if date.month() != self.month {
                continue;
            }
            self.draw_date_cell(fb, date);
        }
    }

    fn draw_day<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>, day: u8) {
        let date = Date {
            year: self.month.year,
            month: self.month.month,
            day,
        };
        self.draw_date_cell(fb, date);
    }

    fn draw_date_cell<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>, date: Date) {
        let Some((cx, cy)) = cell_centre_at(self.month, date, self.week_of) else {
            return;
        };
        let centre = Point::new(cx, cy);
        let (font, colour) = if date == self.today {
            let _ = icons::disc(fb, centre, l::DAY_MARK_D, Gray4::BLACK);
            (FontId::DayToday, Gray4::WHITE)
        } else if date == self.selected {
            let _ = icons::ring(fb, centre, l::DAY_MARK_D, l::SELECTED_LINE, Gray4::BLACK);
            (FontId::Day, Gray4::BLACK)
        } else {
            (FontId::Day, day_colour(date.month(), date.day))
        };
        let label = DayLabel::new(date.day);
        text::draw_text(
            fb,
            font,
            Point::new(cx, text::centre_baseline(font, cy)),
            Align::Center,
            colour,
            label.as_str(),
        );
    }

    /// True when the "today" button shows: the selected day is not today (spec 3.3,
    /// e1003-calendar #192).
    #[must_use]
    pub fn shows_today_button(&self) -> bool {
        self.selected != self.today
    }

    fn draw_today_button<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        if !self.shows_today_button() {
            return;
        }
        let _ = icons::button(
            fb,
            l::TODAY_BUTTON.rectangle(),
            l::BUTTON_RADIUS,
            l::BUTTON_LINE,
            Gray4::BLACK,
            Gray4::BLACK,
        );
        let (cx, cy) = l::TODAY_BUTTON.centre();
        text::draw_text(
            fb,
            FontId::ButtonToday,
            Point::new(cx, text::centre_baseline(FontId::ButtonToday, cy)),
            Align::Center,
            Gray4::WHITE,
            "Dziś",
        );
    }

    /// Maps a touch at `(x, y)` to a target. Hidden buttons and empty cells give `None`.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<GridTarget> {
        if self.has_prev && l::MONTH_PREV.contains(x, y) {
            return Some(GridTarget::PrevMonth);
        }
        if self.has_next && l::MONTH_NEXT.contains(x, y) {
            return Some(GridTarget::NextMonth);
        }
        if self.shows_today_button() && l::TODAY_BUTTON.contains(x, y) {
            return Some(GridTarget::Today);
        }
        if let Some(anchor) = self.week_of {
            return week_hit(anchor, x, y).map(GridTarget::Day);
        }
        grid_hit(self.month, x, y).map(GridTarget::Day)
    }
}

/// The day of `month` under the point, if the point is on a day cell.
#[must_use]
pub fn grid_hit(month: Month, x: i32, y: i32) -> Option<Date> {
    let rows = i32::from(week_rows(month));
    let grid = Rect::new(l::GRID_X, l::GRID_Y, 7 * l::CELL_W, rows * l::CELL_H);
    if !grid.contains(x, y) {
        return None;
    }
    let col = (x - l::GRID_X) / l::CELL_W;
    let row = (y - l::GRID_Y) / l::CELL_H;
    let index = row * 7 + col - i32::from(first_weekday(month));
    let day = u8::try_from(index + 1)
        .ok()
        .filter(|d| (1..=month.days()).contains(d))?;
    Some(Date {
        year: month.year,
        month: month.month,
        day,
    })
}

/// Centre of the cell of `day` (the centre of the day number, spec 3.2).
#[must_use]
pub fn cell_centre(month: Month, day: u8) -> Option<(i32, i32)> {
    if day == 0 || day > month.days() {
        return None;
    }
    let date = Date {
        year: month.year,
        month: month.month,
        day,
    };
    cell_centre_at(month, date, None)
}

/// Cell rectangle of `date` in the grid (full month or collapsed week of `week_of`).
#[must_use]
pub fn cell_rect(month: Month, week_of: Option<Date>, date: Date) -> Option<Rect> {
    let (cx, cy) = cell_centre_at(month, date, week_of)?;
    Some(Rect::new(
        cx - l::CELL_W / 2,
        cy - l::CELL_H / 2,
        l::CELL_W,
        l::CELL_H,
    ))
}

fn cell_centre_at(month: Month, date: Date, week_of: Option<Date>) -> Option<(i32, i32)> {
    let (row, col) = if let Some(anchor) = week_of {
        let col = week_column(anchor, date)?;
        if date.month() != month {
            return None;
        }
        (0, col)
    } else {
        if date.month() != month {
            return None;
        }
        let index = i32::from(first_weekday(month)) + i32::from(date.day) - 1;
        (index / 7, index % 7)
    };
    Some((
        l::GRID_X + col * l::CELL_W + l::CELL_W / 2,
        l::GRID_Y + row * l::CELL_H + l::CELL_H / 2,
    ))
}

/// Column index (0..7) of `date` in the week row that contains `anchor`.
fn week_column(anchor: Date, date: Date) -> Option<i32> {
    let monday = week_start(anchor);
    (0..7i32).find(|&col| add_days(monday, col) == date)
}

/// Cell of `date` in the collapsed week row of `anchor` (any month).
#[must_use]
pub fn week_cell_rect(anchor: Date, date: Date) -> Option<Rect> {
    let col = week_column(anchor, date)?;
    Some(Rect::new(
        l::GRID_X + col * l::CELL_W,
        l::GRID_Y,
        l::CELL_W,
        l::CELL_H,
    ))
}

/// Maps a touch to a day in the collapsed week of `anchor`.
#[must_use]
pub fn week_hit(anchor: Date, x: i32, y: i32) -> Option<Date> {
    let grid = Rect::new(l::GRID_X, l::GRID_Y, 7 * l::CELL_W, l::CELL_H);
    if !grid.contains(x, y) {
        return None;
    }
    let col = (x - l::GRID_X) / l::CELL_W;
    Some(add_days(week_start(anchor), col))
}

fn day_colour(month: Month, day: u8) -> Gray4 {
    let col = (first_weekday(month) + day - 1) % 7;
    if col >= 5 { WEEKEND } else { Gray4::BLACK }
}

pub(crate) fn nav_button<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    area: Rect,
    chevron: Icon,
) {
    let _ = icons::button(
        fb,
        area.rectangle(),
        l::BUTTON_RADIUS,
        l::BUTTON_LINE,
        Gray4::WHITE,
        Gray4::BLACK,
    );
    let inset = (area.w - i32::from(l::CHEVRON)) / 2;
    let origin = Point::new(area.x + inset, area.y + inset);
    let _ = icons::draw(fb, chevron, origin, l::CHEVRON, Style::NORMAL);
}

fn draw_weekdays<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let y = text::centre_baseline(FontId::Weekday, l::WEEKDAYS.centre().1);
    for (col, letter) in (0i32..).zip(WEEKDAY_LETTERS) {
        let x = l::WEEKDAYS.x + col * l::CELL_W + l::CELL_W / 2;
        text::draw_text(
            fb,
            FontId::Weekday,
            Point::new(x, y),
            Align::Center,
            SECONDARY,
            letter,
        );
    }
}

/// A day number as text without allocation.
struct DayLabel {
    buf: [u8; 2],
    len: usize,
}

impl DayLabel {
    fn new(day: u8) -> Self {
        let day = day.min(99);
        if day < 10 {
            Self {
                buf: [b'0' + day, 0],
                len: 1,
            }
        } else {
            Self {
                buf: [b'0' + day / 10, b'0' + day % 10],
                len: 2,
            }
        }
    }

    fn as_str(&self) -> &str {
        self.buf
            .get(..self.len)
            .and_then(|b| core::str::from_utf8(b).ok())
            .unwrap_or("")
    }
}
