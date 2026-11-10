//! The day list in the right column (UI spec v6.0, sections 3.4 and 5).
//!
//! Row order: one all-day row (when the day has all-day events), then the timed events by
//! start time. Rows that do not fit go to the next page; the pager band shows only when
//! there are two or more pages.

mod pages;
#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::calendar::weekday;
use crate::contract::{Child, Date, Event, Time};
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::layout::{self as l, Rect};
use crate::month_grid::nav_button;
use crate::text::{self, Align, FontId};

pub use pages::{Page, paginate};

/// Grey of secondary text (end time, the dot between all-day titles).
const SECONDARY: Gray4 = Gray4::new(5);
/// End time on a "now" row.
const NOW_END: Gray4 = Gray4::new(3);
/// Background of a "now" row and inside of the T badge.
const LIGHT: Gray4 = Gray4::new(13);
/// Background of the header of another day.
const HEADER_BG: Gray4 = Gray4::new(14);
/// Row separators.
const SEPARATOR: Gray4 = Gray4::new(10);

/// Text of an empty day (spec 3.4, open question O5).
pub const EMPTY_TEXT: &str = "Brak wydarzeń";

/// What a touch on the day list hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayListTarget {
    /// The left half of the pager band (not on the first page).
    PrevPage,
    /// The right half of the pager band (not on the last page).
    NextPage,
}

/// The day list content.
#[derive(Debug, Clone, Copy)]
pub struct DayListView<'a> {
    /// Shown day.
    pub day: Date,
    /// Today (local date).
    pub today: Date,
    /// Local time now; marks the "now" rows when the shown day is today.
    pub now: Time,
    /// All events; the view picks the ones of `day`.
    pub events: &'a [Event],
    /// Shown page, from 0. A page after the last shows the last page.
    pub page: u8,
}

impl DayListView<'_> {
    /// All-day titles and timed events of the shown day, timed events sorted by start.
    fn rows(&self) -> (Vec<&Event>, Vec<&Event>) {
        let of_day = self.events.iter().filter(|e| e.date == self.day);
        let (all_day, mut timed): (Vec<&Event>, Vec<&Event>) =
            of_day.partition(|e| e.all_day || e.start.is_none());
        timed.sort_by_key(|e| e.start);
        (all_day, timed)
    }

    fn top(&self) -> i32 {
        if self.day == self.today {
            l::LIST_TOP
        } else {
            l::LIST_TOP_OTHER_DAY
        }
    }

    /// The pages of the shown day.
    #[must_use]
    pub fn pages(&self) -> Vec<Page> {
        let (all_day, timed) = self.rows();
        paginate(
            !all_day.is_empty(),
            timed.len(),
            l::LIST_BOTTOM - self.top(),
        )
    }

    /// The shown page number, limited to the last page.
    #[must_use]
    pub fn current_page(&self) -> u8 {
        let last = self.pages().len().saturating_sub(1);
        u8::try_from(last).map_or(self.page, |last| self.page.min(last))
    }

    /// Paints the list on the frame (rows, header of another day, pager).
    pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        if self.day != self.today {
            draw_header(fb, self.day);
        }
        let (all_day, timed) = self.rows();
        let pages = self.pages();
        let index = usize::from(self.current_page());
        let Some(page) = pages.get(index) else {
            return;
        };
        let mut y = self.top();
        if all_day.is_empty() && timed.is_empty() {
            let centre = i32::midpoint(self.top(), l::LIST_BOTTOM);
            let base = text::centre_baseline(FontId::EventTitle, centre);
            let mid = l::RIGHT_X + l::RIGHT_W / 2;
            text::draw_text(
                fb,
                FontId::EventTitle,
                Point::new(mid, base),
                Align::Center,
                Gray4::BLACK,
                EMPTY_TEXT,
            );
            return;
        }
        if page.all_day {
            draw_all_day(fb, y, &all_day);
            y += l::ALL_DAY_H;
        }
        for event in timed
            .get(page.first..page.first + page.count)
            .unwrap_or(&[])
        {
            draw_timed(fb, y, event, self.is_now(event));
            y += l::ROW_H;
        }
        if pages.len() > 1 {
            draw_pager(fb, index, pages.len());
        }
    }

    fn is_now(&self, event: &Event) -> bool {
        let (Some(start), Some(end)) = (event.start, event.end) else {
            return false;
        };
        self.day == self.today && start <= self.now && self.now < end
    }

    /// Maps a touch to a target. Hidden pager buttons give `None`.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Option<DayListTarget> {
        let pages = self.pages().len();
        day_list_hit(x, y, usize::from(self.current_page()), pages)
    }
}

/// Pager hit test: the left half of the band goes back, the right half forward.
#[must_use]
pub fn day_list_hit(x: i32, y: i32, page: usize, pages: usize) -> Option<DayListTarget> {
    if pages < 2 || !l::PAGER.contains(x, y) {
        return None;
    }
    let left = x < l::PAGER.x + l::PAGER.w / 2;
    match (left, page > 0, page + 1 < pages) {
        (true, true, _) => Some(DayListTarget::PrevPage),
        (false, _, true) => Some(DayListTarget::NextPage),
        _ => None,
    }
}

/// Polish name of the weekday (Monday = 0), as in the header of another day.
#[must_use]
pub fn weekday_name(day: Date) -> &'static str {
    const NAMES: [&str; 7] = [
        "Poniedziałek",
        "Wtorek",
        "Środa",
        "Czwartek",
        "Piątek",
        "Sobota",
        "Niedziela",
    ];
    NAMES.get(usize::from(weekday(day))).copied().unwrap_or("")
}

fn fill<D: DrawTarget<Color = Gray4>>(target: &mut D, r: Rect, colour: Gray4) {
    let _ = target.fill_solid(&r.rectangle(), colour);
}

fn draw_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, day: Date) {
    let h = l::DAY_HEADER;
    fill(fb, h, HEADER_BG);
    fill(fb, Rect::new(h.x, h.y + h.h - 4, h.w, 4), Gray4::BLACK);
    let label = alloc::format!("{} {}", weekday_name(day), day.day);
    let base = text::centre_baseline(FontId::DayHeader, h.centre().1);
    text::draw_text(
        fb,
        FontId::DayHeader,
        Point::new(h.x + l::MARGIN, base),
        Align::Left,
        Gray4::BLACK,
        &label,
    );
}

fn draw_all_day<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, y: i32, events: &[&Event]) {
    let font = FontId::AllDay;
    let base = text::centre_baseline(font, y + l::ALL_DAY_H / 2);
    let right = l::RIGHT_X + l::RIGHT_W - l::MARGIN;
    let mut x = l::RIGHT_X + l::MARGIN;
    let sep = " · ";
    for (i, event) in events.iter().enumerate() {
        if i > 0 {
            x += width(text::draw_text(
                fb,
                font,
                Point::new(x, base),
                Align::Left,
                SECONDARY,
                sep,
            ));
        }
        let room = u32::try_from(right - x).unwrap_or(0);
        let title = text::fit_ellipsis(font, &event.title, room);
        x += width(text::draw_text(
            fb,
            font,
            Point::new(x, base),
            Align::Left,
            Gray4::BLACK,
            &title,
        ));
        if title != event.title {
            break;
        }
    }
    fill(
        fb,
        Rect::new(l::RIGHT_X, y + l::ALL_DAY_H - 4, l::RIGHT_W, 4),
        Gray4::BLACK,
    );
}

fn width(w: u32) -> i32 {
    i32::try_from(w).unwrap_or(i32::MAX)
}

fn draw_timed<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    y: i32,
    event: &Event,
    now: bool,
) {
    let cy = y + l::ROW_H / 2;
    if now {
        fill(
            fb,
            Rect::new(l::RIGHT_X, y, l::RIGHT_W, l::ROW_H - 2),
            LIGHT,
        );
    } else {
        fill(
            fb,
            Rect::new(l::RIGHT_X, y + l::ROW_H - 2, l::RIGHT_W, 2),
            SEPARATOR,
        );
    }
    draw_badge(
        fb,
        Point::new(l::RIGHT_X + l::MARGIN, cy - l::BADGE / 2),
        event.child,
        now,
    );
    draw_times(fb, cy, event, now);
    let room = u32::try_from(l::TITLE_RIGHT - l::TITLE_X).unwrap_or(0);
    let title = text::fit_ellipsis(FontId::EventTitle, &event.title, room);
    let base = text::centre_baseline(FontId::EventTitle, cy);
    text::draw_text(
        fb,
        FontId::EventTitle,
        Point::new(l::TITLE_X, base),
        Align::Left,
        Gray4::BLACK,
        &title,
    );
}

/// Start (bold) and end (small, grey) as one block centred on the row.
fn draw_times<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    cy: i32,
    event: &Event,
    now: bool,
) {
    let Some(start) = event.start else {
        return;
    };
    let start_cap = i32::from(text::px(FontId::TimeStart)) * 7 / 10;
    let end_cap = i32::from(text::px(FontId::TimeEnd)) * 7 / 10;
    let gap = 14;
    let x = l::TIME_X;
    let Some(end) = event.end else {
        let base = text::centre_baseline(FontId::TimeStart, cy);
        text::draw_text(
            fb,
            FontId::TimeStart,
            Point::new(x, base),
            Align::Left,
            Gray4::BLACK,
            &hhmm(start),
        );
        return;
    };
    let top = cy - (start_cap + gap + end_cap) / 2;
    text::draw_text(
        fb,
        FontId::TimeStart,
        Point::new(x, top + start_cap),
        Align::Left,
        Gray4::BLACK,
        &hhmm(start),
    );
    let end_colour = if now { NOW_END } else { SECONDARY };
    let end_base = top + start_cap + gap + end_cap;
    text::draw_text(
        fb,
        FontId::TimeEnd,
        Point::new(x, end_base),
        Align::Left,
        end_colour,
        &hhmm(end),
    );
}

/// `HH:MM`.
#[must_use]
pub fn hhmm(t: Time) -> String {
    alloc::format!("{:02}:{:02}", t.hour, t.minute)
}

/// Badge M / A / T (spec 5): 60 x 60 square, letter 36 px centred.
fn draw_badge<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    at: Point,
    child: Child,
    now: bool,
) {
    let Some(letter) = child.badge() else {
        return;
    };
    let (fill_colour, line, ink) = match child {
        Child::M => (Gray4::BLACK, 0, Gray4::WHITE),
        Child::T if !now => (LIGHT, 4, Gray4::BLACK),
        _ => (Gray4::WHITE, 4, Gray4::BLACK),
    };
    let side = u32::try_from(l::BADGE).unwrap_or(0);
    let area = Rectangle::new(at, embedded_graphics_core::geometry::Size::new(side, side));
    let _ = icons::button(fb, area, 0, line, fill_colour, Gray4::BLACK);
    let mut buf = [0u8; 4];
    let centre = Point::new(
        at.x + l::BADGE / 2,
        text::centre_baseline(FontId::Badge, at.y + l::BADGE / 2),
    );
    text::draw_text(
        fb,
        FontId::Badge,
        centre,
        Align::Center,
        ink,
        letter.encode_utf8(&mut buf),
    );
}

fn draw_pager<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, page: usize, pages: usize) {
    let band = l::PAGER;
    fill(fb, Rect::new(band.x, band.y, band.w, 4), Gray4::BLACK);
    let button_y = band.y + (band.h - 88) / 2;
    if page > 0 {
        nav_button(
            fb,
            Rect::new(band.x + l::MARGIN, button_y, 88, 88),
            Icon::Prev,
        );
    }
    if page + 1 < pages {
        nav_button(
            fb,
            Rect::new(band.x + band.w - l::MARGIN - 88, button_y, 88, 88),
            Icon::Next,
        );
    }
    let count = i32::try_from(pages).unwrap_or(0);
    let (cx, cy) = band.centre();
    let first = cx - (count - 1) * l::DOT_STEP / 2;
    for i in 0..count {
        let current = usize::try_from(i).is_ok_and(|i| i == page);
        let d = i32::from(l::DOT_D);
        let at = Point::new(first + i * l::DOT_STEP - d / 2, cy - d / 2);
        let _ = icons::draw(fb, Icon::PageDot { current }, at, l::DOT_D, Style::NORMAL);
    }
}
