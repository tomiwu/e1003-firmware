//! The day list in the right column (UI spec v6.0, sections 3.4 and 5).
//!
//! Row order: one all-day row (when the day has all-day events), then the timed events by
//! start time. The list has no pages: the rows get smaller until they fit (see [`fit`]).

mod ladder;
#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};
use embedded_graphics_core::primitives::Rectangle;

use crate::calendar::{month_genitive, weekday};
use crate::contract::{Child, Date, Event, Time};
use crate::framebuffer::FrameBuffer;
use crate::icons;
use crate::layout::{self as l, Rect};
use crate::text::{self, Align, FontId};

pub use ladder::{Fit, LADDER, fit};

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
    /// Bottom of the list rows. Default [`l::LIST_BOTTOM`].
    pub list_bottom: i32,
}

impl<'a> DayListView<'a> {
    /// A view with the default list bottom.
    #[must_use]
    pub fn new(day: Date, today: Date, now: Time, events: &'a [Event]) -> Self {
        Self {
            day,
            today,
            now,
            events,
            list_bottom: l::LIST_BOTTOM,
        }
    }

    /// Sets the bottom edge of the list area.
    #[must_use]
    pub fn list_bottom(self, bottom: i32) -> Self {
        Self {
            list_bottom: bottom,
            ..self
        }
    }

    /// All-day titles and timed events of the shown day, timed events sorted by start.
    #[must_use]
    pub fn rows(&self) -> (Vec<&Event>, Vec<&Event>) {
        let of_day = self.events.iter().filter(|e| e.date == self.day);
        let (all_day, mut timed): (Vec<&Event>, Vec<&Event>) =
            of_day.partition(|e| e.all_day || e.start.is_none());
        timed.sort_by_key(|e| e.start);
        (all_day, timed)
    }

    /// Top of the list rows.
    #[must_use]
    pub fn top(&self) -> i32 {
        if self.day == self.today {
            l::LIST_TOP
        } else {
            l::LIST_TOP_OTHER_DAY
        }
    }

    /// How the rows of the shown day fit in the list.
    #[must_use]
    pub fn fit(&self) -> Fit {
        let (all_day, timed) = self.rows();
        fit(
            !all_day.is_empty(),
            timed.len(),
            self.list_bottom - self.top(),
        )
    }

    /// Paints the list on the frame (header of another day, then the rows).
    pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        if self.day != self.today {
            draw_header(fb, self.day);
        }
        let (all_day, timed) = self.rows();
        if all_day.is_empty() && timed.is_empty() {
            self.draw_empty(fb);
            return;
        }
        self.draw_rows(fb, &all_day, &timed);
    }

    /// Paints the all-day row, the timed rows that show, and the `+N` row.
    fn draw_rows<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        all_day: &[&Event],
        timed: &[&Event],
    ) {
        let fit = self.fit();
        let row = |y: i32| Rect::new(l::RIGHT_X, y, l::RIGHT_W, fit.row_h);
        let mut y = self.top();
        if fit.all_day_h > 0 {
            draw_all_day(fb, y, fit.all_day_h, all_day);
            y += fit.all_day_h;
        }
        for event in timed.iter().take(fit.shown) {
            draw_timed(fb, row(y), event, self.is_now(event));
            y += fit.row_h;
        }
        if fit.more > 0 {
            draw_more(fb, row(y), fit.more);
        }
    }

    fn draw_empty<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let centre = i32::midpoint(self.top(), self.list_bottom);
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
    }

    fn is_now(&self, event: &Event) -> bool {
        let (Some(start), Some(end)) = (event.start, event.end) else {
            return false;
        };
        self.day == self.today && start <= self.now && self.now < end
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

/// Header label when the selected day is not today: `{weekday}, {day} {month_genitive}`.
#[must_use]
pub fn header_text(day: Date) -> String {
    alloc::format!(
        "{}, {} {}",
        weekday_name(day),
        day.day,
        month_genitive(day.month)
    )
}

fn fill<D: DrawTarget<Color = Gray4>>(target: &mut D, r: Rect, colour: Gray4) {
    let _ = target.fill_solid(&r.rectangle(), colour);
}

fn draw_header<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, day: Date) {
    let h = l::DAY_HEADER;
    fill(fb, h, HEADER_BG);
    fill(fb, Rect::new(h.x, h.y + h.h - 4, h.w, 4), Gray4::BLACK);
    let label = header_text(day);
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

fn draw_all_day<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    y: i32,
    h: i32,
    events: &[&Event],
) {
    let font = FontId::AllDay;
    let base = text::centre_baseline(font, y + h / 2);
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
        Rect::new(l::RIGHT_X, y + h - 4, l::RIGHT_W, 4),
        Gray4::BLACK,
    );
}

fn width(w: u32) -> i32 {
    i32::try_from(w).unwrap_or(i32::MAX)
}

/// Paints the row background: light for a "now" row, else a separator at the bottom.
fn draw_row_base<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, row: Rect, now: bool) {
    if now {
        fill(fb, Rect::new(row.x, row.y, row.w, row.h - 2), LIGHT);
    } else {
        fill(fb, Rect::new(row.x, row.y + row.h - 2, row.w, 2), SEPARATOR);
    }
}

fn draw_timed<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    row: Rect,
    event: &Event,
    now: bool,
) {
    let cy = row.y + row.h / 2;
    draw_row_base(fb, row, now);
    let shift = draw_markers(fb, cy, &event.markers(), now);
    draw_times(fb, cy, event, now, shift);
    let title_x = l::TITLE_X + shift;
    let room = u32::try_from(l::TITLE_RIGHT - title_x).unwrap_or(0);
    let title = text::fit_ellipsis(FontId::EventTitle, &event.title, room);
    let base = text::centre_baseline(FontId::EventTitle, cy);
    text::draw_text(
        fb,
        FontId::EventTitle,
        Point::new(title_x, base),
        Align::Left,
        Gray4::BLACK,
        &title,
    );
}

/// Draws person markers left to right. Returns the shift for the time and title columns.
fn draw_markers<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    cy: i32,
    markers: &[Child],
    now: bool,
) -> i32 {
    let extra = i32::try_from(markers.len().saturating_sub(1)).unwrap_or(0);
    let shift = extra * l::BADGE_STEP;
    let mut x = l::RIGHT_X + l::MARGIN;
    for &child in markers {
        draw_badge(fb, Point::new(x, cy - l::BADGE / 2), child, now);
        x += l::BADGE_STEP;
    }
    shift
}

/// The `+N` row: the number of events that do not show.
fn draw_more<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, row: Rect, more: usize) {
    draw_row_base(fb, row, false);
    let base = text::centre_baseline(FontId::EventTitle, row.y + row.h / 2);
    text::draw_text(
        fb,
        FontId::EventTitle,
        Point::new(l::TIME_X, base),
        Align::Left,
        Gray4::BLACK,
        &alloc::format!("+{more}"),
    );
}

/// Start (bold) and end (small, grey) as one block centred on the row.
///
/// `shift` moves the time column right when the row has extra person markers.
fn draw_times<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    cy: i32,
    event: &Event,
    now: bool,
    shift: i32,
) {
    let Some(start) = event.start else {
        return;
    };
    let start_cap = i32::from(text::px(FontId::TimeStart)) * 7 / 10;
    let end_cap = i32::from(text::px(FontId::TimeEnd)) * 7 / 10;
    let gap = 14;
    let x = l::TIME_X + shift;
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
