//! The day list in the right column (UI spec v6.0, sections 3.4 and 5).
//!
//! Row order: all-day events first (one row each), then timed events by start time. The list
//! has no pages: the rows get smaller until they fit (see [`fit`]).

mod ladder;
mod status;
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
use crate::event_status::{self, Title};
use crate::framebuffer::FrameBuffer;
use crate::icons;
use crate::layout::{self as l, Rect};
use crate::text::{self, Align, FontId};

pub use ladder::{Fit, LADDER, fit};
use status::{Line, RowInk, row_ink};

/// Label in the time column of an all-day row.
pub const ALL_DAY_LABEL: &str = "Cały dzień";
/// Stacked lines of [`ALL_DAY_LABEL`] when the full string does not fit on one line.
pub const ALL_DAY_LABEL_LINES: [&str; 2] = ["Cały", "dzień"];

/// Background of a "now" row and inside of the T badge.
const LIGHT: Gray4 = Gray4::new(13);
/// Row separators.
const SEPARATOR: Gray4 = Gray4::new(10);
/// The rule under the last all-day row, above the first timed row (#250).
const ALL_DAY_RULE: Gray4 = Gray4::BLACK;
/// Height of [`ALL_DAY_RULE`] in px: the place of the [`SEPARATOR`] at the bottom of the last
/// all-day row. A thicker rule touches the descenders of a two-line title.
const ALL_DAY_RULE_H: i32 = 2;

/// The mark in the exam badge (#221).
const EXAM_MARK: char = '!';

/// Width of the sun icon of an empty day (#219 U5).
const EMPTY_SUN: u16 = 160;

/// The day list content.
#[derive(Debug, Clone, Copy)]
pub struct DayListView<'a> {
    /// Shown day.
    pub day: Date,
    /// Today (local date).
    pub today: Date,
    /// Local time now; marks the "now" rows and the rows that ended when the shown day is
    /// today.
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

    /// Top Y of the list rows ([`l::LIST_TOP`]); the same for today and every other day.
    #[must_use]
    pub const fn top(&self) -> i32 {
        l::LIST_TOP
    }

    /// How the rows of the shown day fit in the list.
    #[must_use]
    pub fn fit(&self) -> Fit {
        let (all_day, timed) = self.rows();
        fit(all_day.len(), timed.len(), self.list_bottom - self.top())
    }

    /// Paints the list on the frame.
    pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let (all_day, timed) = self.rows();
        if all_day.is_empty() && timed.is_empty() {
            self.draw_empty(fb);
            return;
        }
        self.draw_rows(fb, &all_day, &timed);
    }

    /// Paints all-day rows, the timed rows that show, and the `+N` row.
    fn draw_rows<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        all_day: &[&Event],
        timed: &[&Event],
    ) {
        let fit = self.fit();
        let row = |y: i32| Rect::new(l::RIGHT_X, y, l::RIGHT_W, fit.row_h);
        let mut y = self.top();
        for event in all_day {
            draw_all_day(fb, row(y), event);
            y += fit.row_h;
        }
        if !all_day.is_empty() && !timed.is_empty() {
            draw_all_day_rule(fb, y);
        }
        for event in timed.iter().take(fit.shown) {
            draw_timed(fb, row(y), event, self.is_now(event), self.is_ended(event));
            y += fit.row_h;
        }
        if fit.more > 0 {
            draw_more(fb, row(y), fit.more);
        }
    }

    /// A large sun in the centre of the list, no text (#219 U5).
    fn draw_empty<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let half = i32::from(EMPTY_SUN) / 2;
        let at = Point::new(
            l::RIGHT_X + l::RIGHT_W / 2 - half,
            i32::midpoint(self.top(), self.list_bottom) - half,
        );
        let sun = icons::Icon::Weather {
            kind: icons::WeatherKind::Clear,
        };
        let _ = icons::draw(fb, sun, at, EMPTY_SUN, icons::Style::NORMAL);
    }

    fn is_now(&self, event: &Event) -> bool {
        let (Some(start), Some(end)) = (event.start, event.end) else {
            return false;
        };
        self.day == self.today
            && (start..end).contains(&self.now)
            && !event_status::is_cancelled(&event.title)
    }

    /// True when the shown day is today and the event ended at or before now. An event with
    /// no end, or with an end before its start (after midnight), did not end.
    fn is_ended(&self, event: &Event) -> bool {
        let (Some(start), Some(end)) = (event.start, event.end) else {
            return false;
        };
        self.day == self.today && start <= end && end <= self.now
    }
}

/// Polish name of the weekday (Monday = 0).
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

/// Right edge of the time column before the title gap.
fn time_column_end(row_h: i32, shift: i32) -> i32 {
    title_x(row_h) + shift - l::TIME_TITLE_GAP
}

/// Paints the all-day label in the time column without crossing [`title_x`].
fn draw_all_day_label<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    row: Rect,
    at_x: i32,
    shift: i32,
    colour: Gray4,
) {
    let end = time_column_end(row.h, shift);
    let room = u32::try_from(end - at_x).unwrap_or(0);
    let one = text::measure(FontId::TimeStart, ALL_DAY_LABEL);
    if one <= room {
        let base = text::centre_baseline(FontId::TimeStart, row.y + row.h / 2);
        ink(
            fb,
            FontId::TimeStart,
            Point::new(at_x, base),
            colour,
            ALL_DAY_LABEL,
        );
        return;
    }
    if stacked(row.h) {
        let top = row.y + row.h / 2 - time_block_h() / 2 + cap(FontId::TimeStart);
        ink(
            fb,
            FontId::TimeStart,
            Point::new(at_x, top),
            colour,
            ALL_DAY_LABEL_LINES[0],
        );
        let bottom = top + TIME_GAP + cap(FontId::TimeStart);
        ink(
            fb,
            FontId::TimeStart,
            Point::new(at_x, bottom),
            colour,
            ALL_DAY_LABEL_LINES[1],
        );
        return;
    }
    let base = text::centre_baseline(FontId::TimeStart, row.y + row.h / 2);
    let label = text::fit_ellipsis(FontId::TimeStart, ALL_DAY_LABEL, room);
    ink(
        fb,
        FontId::TimeStart,
        Point::new(at_x, base),
        colour,
        &label,
    );
}

/// Paints one all-day event like a timed row: label, markers, title.
fn draw_all_day<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, row: Rect, event: &Event) {
    let cy = row.y + row.h / 2;
    let title = event_status::parse(&event.title);
    draw_row_base(fb, row, false);
    let markers = event.markers();
    let shift = draw_markers(fb, cy, &markers, false);
    let colour = row_ink(&title, false);
    draw_all_day_label(fb, row, l::TIME_X + shift, shift, colour.main);
    draw_status_title(fb, row, shift, event, &title, colour.main);
}

/// Paints the exam badge (#221) of `event`, the clean title of the row after it and the
/// status style (#202).
fn draw_status_title<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    row: Rect,
    shift: i32,
    event: &Event,
    title: &Title,
    colour: Gray4,
) {
    let cy = row.y + row.h / 2;
    let exam = draw_exam_badge(fb, title_x(row.h) + shift, cy, event.exam);
    let lines = draw_event_title(fb, row.h, shift + exam, cy, &title.text, colour);
    status::draw(fb, title, event.markers().len(), cy, &lines);
}

/// Paints the exam badge at `x` when `exam` is true: a person-badge square, filled black, with
/// a white bold [`EXAM_MARK`], centred on `cy`. Returns the title shift: [`l::BADGE_STEP`],
/// or 0 with no badge.
fn draw_exam_badge<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    x: i32,
    cy: i32,
    exam: bool,
) -> i32 {
    if !exam {
        return 0;
    }
    let at = Point::new(x, cy - l::BADGE / 2);
    draw_square(fb, at, BadgeInk::FILLED, EXAM_MARK);
    l::BADGE_STEP
}

/// Paints [`ALL_DAY_RULE`] across the list width with its bottom edge at `bottom`.
fn draw_all_day_rule<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, bottom: i32) {
    let rule = Rect::new(
        l::RIGHT_X,
        bottom - ALL_DAY_RULE_H,
        l::RIGHT_W,
        ALL_DAY_RULE_H,
    );
    fill(fb, rule, ALL_DAY_RULE);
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
    ended: bool,
) {
    let cy = row.y + row.h / 2;
    let title = event_status::parse(&event.title);
    draw_row_base(fb, row, now);
    let markers = event.markers();
    let shift = draw_markers(fb, cy, &markers, now);
    let colour = row_ink(&title, ended);
    draw_times(fb, row, event, shift, colour);
    draw_status_title(fb, row, shift, event, &title, colour.main);
}

/// Paints an event title in the title column of a row of `row_h` px: one line, or two lines
/// when the title is cut at one line and the row holds two (see [`title_lines`]).
/// Returns the drawn lines.
fn draw_event_title<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    row_h: i32,
    shift: i32,
    cy: i32,
    title: &str,
    colour: Gray4,
) -> Vec<Line> {
    let left = title_x(row_h) + shift;
    let room = u32::try_from(l::TITLE_RIGHT - left).unwrap_or(0);
    let lines = title_lines(title, room, row_h);
    let first = text::centre_baseline(FontId::EventTitle, cy)
        - i32::try_from(lines.len() - 1).unwrap_or(0) * TITLE_PITCH / 2;
    (0i32..)
        .zip(lines.iter())
        .map(|(i, line)| {
            let at = Point::new(left, first + i * TITLE_PITCH);
            let w = ink(fb, FontId::EventTitle, at, colour, line);
            Line { at, w }
        })
        .collect()
}

/// Distance between the baselines of a two-line title.
const TITLE_PITCH: i32 = 56;
/// Least space above and below the caps of a two-line title.
const TITLE_PAD: i32 = 12;

/// True when a row of `row_h` px holds two title lines with [`TITLE_PAD`] above and below.
fn two_title_lines(row_h: i32) -> bool {
    row_h >= TITLE_PITCH + cap(FontId::EventTitle) + 2 * TITLE_PAD
}

/// The lines of `title` in `room` px: one line when it fits or the row holds one line (cut
/// with `…`), else two lines with `…` only at the end of line 2.
fn title_lines(title: &str, room: u32, row_h: i32) -> Vec<String> {
    let one = text::fit_ellipsis(FontId::EventTitle, title, room);
    if one == title || !two_title_lines(row_h) {
        return alloc::vec![one];
    }
    crate::slot::wrap(FontId::EventTitle, title, room, 2)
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

/// Least clear space between the end time of one row and the start time of the next row.
const MIN_ROW_CLEAR: i32 = 16;
/// Vertical gap between the start time and the end time of a stacked row.
const TIME_GAP: i32 = 12;
/// Text between the start and the end of a one-line time (`10:00–11:30`).
const INLINE_SEP: &str = "–";

/// Cap height of a time font: the height of its digits.
fn cap(font: FontId) -> i32 {
    i32::from(text::px(font)) * 7 / 10
}

/// Height of a stacked time block: start cap, gap and end cap.
fn time_block_h() -> i32 {
    cap(FontId::TimeStart) + TIME_GAP + cap(FontId::TimeEnd)
}

/// Digit ink that can go past the cap estimate of [`cap`], for the start and the end font.
const CAP_OVERSHOOT: i32 = 2;

/// True when a row of `row_h` px holds the start and the end on two lines with
/// [`MIN_ROW_CLEAR`] to the next row. Else the row shows the end on the start line.
fn stacked(row_h: i32) -> bool {
    row_h - time_block_h() - CAP_OVERSHOOT >= MIN_ROW_CLEAR
}

/// Left edge of the title column at the ladder step `row_h`. The same for every row.
fn title_x(row_h: i32) -> i32 {
    if stacked(row_h) {
        l::TITLE_X
    } else {
        l::TITLE_X_INLINE
    }
}

/// Draws `s` left-aligned in `colour`. Returns the advance width.
fn ink<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    at: Point,
    colour: Gray4,
    s: &str,
) -> i32 {
    width(text::draw_text(fb, font, at, Align::Left, colour, s))
}

/// Start (bold) and end (bold, smaller) times of a row centred in `row`.
///
/// When the row is high enough (see [`stacked`]), the end is below the start. Else the end
/// follows the start on one line. `shift` moves the time column right for extra markers.
fn draw_times<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    row: Rect,
    event: &Event,
    shift: i32,
    colour: RowInk,
) {
    let Some(start) = event.start else {
        return;
    };
    let at = Point::new(l::TIME_X + shift, row.y + row.h / 2);
    match event.end {
        Some(end) if stacked(row.h) => draw_stacked(fb, at, colour, start, end),
        end => draw_inline(fb, at, colour, start, end),
    }
}

/// Start above end, as one block centred on `at.y`.
fn draw_stacked<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    at: Point,
    colour: RowInk,
    start: Time,
    end: Time,
) {
    let base = at.y - time_block_h() / 2 + cap(FontId::TimeStart);
    let start_at = Point::new(at.x, base);
    ink(fb, FontId::TimeStart, start_at, colour.main, &hhmm(start));
    let end_base = base + TIME_GAP + cap(FontId::TimeEnd);
    let end_at = Point::new(at.x, end_base);
    ink(fb, FontId::TimeEnd, end_at, colour.end, &hhmm(end));
}

/// Start and, when known, `–end` on one line centred on `at.y`.
fn draw_inline<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    at: Point,
    colour: RowInk,
    start: Time,
    end: Option<Time>,
) {
    let base = text::centre_baseline(FontId::TimeStart, at.y);
    let start_at = Point::new(at.x, base);
    let w = ink(fb, FontId::TimeStart, start_at, colour.main, &hhmm(start));
    if let Some(end) = end {
        let tail = alloc::format!("{INLINE_SEP}{}", hhmm(end));
        ink(
            fb,
            FontId::TimeEnd,
            Point::new(at.x + w, base),
            colour.end,
            &tail,
        );
    }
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
    let ink = match child {
        Child::M => BadgeInk::FILLED,
        Child::T if !now => BadgeInk {
            fill: LIGHT,
            ..BadgeInk::FRAMED
        },
        _ => BadgeInk::FRAMED,
    };
    draw_square(fb, at, ink, letter);
}

/// Fill, frame line and text ink of a badge square.
#[derive(Debug, Clone, Copy)]
struct BadgeInk {
    fill: Gray4,
    line: u16,
    ink: Gray4,
}

impl BadgeInk {
    /// Black square, white mark (badge M and the exam badge).
    const FILLED: Self = Self {
        fill: Gray4::BLACK,
        line: 0,
        ink: Gray4::WHITE,
    };
    /// White square with a black frame, black mark.
    const FRAMED: Self = Self {
        fill: Gray4::WHITE,
        line: 4,
        ink: Gray4::BLACK,
    };
}

/// A [`l::BADGE`] square at `at` with `mark` in [`FontId::Badge`] at its centre.
fn draw_square<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    at: Point,
    ink: BadgeInk,
    mark: char,
) {
    let side = u32::try_from(l::BADGE).unwrap_or(0);
    let area = Rectangle::new(at, embedded_graphics_core::geometry::Size::new(side, side));
    let _ = icons::button(fb, area, 0, ink.line, ink.fill, Gray4::BLACK);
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
        ink.ink,
        mark.encode_utf8(&mut buf),
    );
}
