//! Touch flows of the home screen (UI spec v6.0, section 8): a tap changes the view and gives
//! the rectangles that the panel refreshes. The firmware and the tests call the same code.
//!
//! The payment list, the full QR card and the QR card of the slot are in [`payments`]. A tap
//! never executes a payment. "Skip" and a finished "paid" hold give a [`Mark`]: the caller
//! changes the status in its copy of the data.

#[cfg(test)]
mod payment_tests;
mod payments;
#[cfg(test)]
mod tests;

use alloc::vec;
use alloc::vec::Vec;

use crate::calendar::{first_weekday, next_month, prev_month};
use crate::contract::{Data, Date, Month, PayStatus};
use crate::day_list::DayListTarget;
use crate::framebuffer::{Area, HEIGHT, WIDTH};
use crate::home::Home;
use crate::input::{self, Point, RouteInput, Target};
use crate::layout::{
    self as l, CELL_H, CELL_W, GRID_X, GRID_Y, MONTH_NEXT, MONTH_PREV, Rect, TODAY_BUTTON,
    WEATHER_BUTTON,
};
use crate::month_grid::GridTarget;
use crate::payment_list::Overlay;
use crate::slot::payment as card;
use crate::slot::{SLOT, SlotState, SlotTarget, SlotView, hit};

/// Day list rows and pager.
const LIST_AREA: Rect = Rect::new(l::RIGHT_X, 114, l::RIGHT_W, 774);
/// The slot with the line above it.
const SLOT_AREA: Rect = Rect::new(SLOT.x, SLOT.y - 4, SLOT.w, SLOT.h + 4);
/// The month grid with its header and the Today button.
const LEFT_COLUMN: Rect = Rect::new(0, 114, 680, 1290);
/// The ✕ of the weather chart.
const WEATHER_CLOSE: Rect = Rect::new(SLOT.x + SLOT.w - 88, SLOT.y, 88, 88);

/// The part of the home screen that a tap changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewState {
    /// The shown month.
    pub month: Month,
    /// The shown day.
    pub selected: Date,
    /// Day list page.
    pub page: u8,
    /// Slot user state.
    pub slot: SlotState,
    /// The payment list or the full QR card.
    pub overlay: Overlay,
}

/// A change of one payment status. It lives in the local copy of the data only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    /// Index in the payments of the contract.
    pub index: usize,
    /// The new status.
    pub status: PayStatus,
    /// The overlay to show after the mark.
    pub overlay: Overlay,
}

/// What the caller does besides the refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Nothing.
    None,
    /// Set the status (see [`apply_mark`]), then draw again.
    Mark(Mark),
    /// The "paid" button is down. When the finger stays for [`crate::input::HOLD_MS`], the
    /// caller calls [`Home::finish_hold`].
    Hold(Mark),
    /// The view leaves the payment list: a full refresh.
    LeaveList,
}

/// What a tap did to the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The rectangles to refresh.
    pub rects: Vec<Rect>,
    /// The control to draw inverted for [`crate::input::INVERT_MS`].
    pub press: Option<Rect>,
    /// The step that the caller does next.
    pub action: Action,
}

impl Change {
    /// A change without a next step.
    #[must_use]
    pub fn new(rects: Vec<Rect>, press: Option<Rect>) -> Self {
        Self {
            rects,
            press,
            action: Action::None,
        }
    }
}

/// Sets the status of a payment in the local copy of the data.
pub fn apply_mark(data: &mut Data, mark: Mark) {
    let payments = data.widgets.as_mut().and_then(|w| w.payments.as_mut());
    if let Some(p) = payments.and_then(|list| list.get_mut(mark.index)) {
        p.status = mark.status;
    }
}

/// The panel area of a rectangle: x edges aligned to 4 px, inside the frame.
#[must_use]
pub fn area(r: Rect) -> Area {
    let x0 = r.x.max(0) / 4 * 4;
    let x1 = ((r.x + r.w).min(i32::from(WIDTH)) + 3) / 4 * 4;
    let y0 = r.y.max(0);
    let y1 = (r.y + r.h).min(i32::from(HEIGHT));
    let px = |v: i32| u16::try_from(v).unwrap_or(0);
    Area {
        x: px(x0),
        y: px(y0),
        w: px(x1.min(i32::from(WIDTH)) - x0),
        h: px(y1 - y0),
    }
}

/// The grid cell of a day, when the day is in `month`.
fn cell(month: Month, date: Date) -> Option<Rect> {
    (date.month() == month).then(|| {
        let index = i32::from(first_weekday(month)) + i32::from(date.day) - 1;
        let (row, col) = (index / 7, index % 7);
        Rect::new(GRID_X + col * CELL_W, GRID_Y + row * CELL_H, CELL_W, CELL_H)
    })
}

/// The half of the pager band that a pager target uses.
fn pager_button(target: DayListTarget) -> Rect {
    let half = l::PAGER.w / 2;
    match target {
        DayListTarget::PrevPage => Rect::new(l::PAGER.x, l::PAGER.y, half, l::PAGER.h),
        DayListTarget::NextPage => Rect::new(l::PAGER.x + half, l::PAGER.y, half, l::PAGER.h),
    }
}

impl Home<'_> {
    /// The view part of the screen.
    #[must_use]
    pub fn view_state(&self) -> ViewState {
        ViewState {
            month: self.month,
            selected: self.selected,
            page: self.page,
            slot: self.slot,
            overlay: self.overlay,
        }
    }

    /// Sets the view part of the screen.
    pub fn set_view(&mut self, view: ViewState) {
        self.month = view.month;
        self.selected = view.selected;
        self.page = view.page;
        self.slot = view.slot;
        self.overlay = view.overlay;
    }

    /// True when the view is the main screen: today, page 0, the slot in its default state.
    #[must_use]
    pub fn is_main(&self) -> bool {
        self.view_state() == self.main_view()
    }

    fn main_view(&self) -> ViewState {
        ViewState {
            month: self.today.month(),
            selected: self.today,
            page: 0,
            slot: SlotState::default(),
            overlay: Overlay::None,
        }
    }

    /// Resets the view to the main screen (Home button, idle return).
    pub fn reset_view(&mut self) {
        let main = self.main_view();
        self.set_view(main);
    }

    /// Handles one tap. `None` when the tap changes nothing.
    pub fn tap(&mut self, at: Point) -> Option<Change> {
        if self.overlay != Overlay::None {
            return self.tap_overlay(at);
        }
        let list = self.day_list();
        let input = RouteInput {
            grid: self.grid(),
            page: usize::from(list.current_page()),
            pages: list.pages().len(),
        };
        match input::route(&input, at)? {
            Target::Grid(t) => self.tap_grid(t),
            Target::DayList(t) => Some(self.tap_pager(t)),
            Target::Weather => Some(self.toggle_weather()),
            Target::Slot(p) => self.tap_slot(p),
        }
    }

    fn tap_grid(&mut self, target: GridTarget) -> Option<Change> {
        match target {
            GridTarget::PrevMonth => Some(self.show_month(prev_month(self.month), MONTH_PREV)),
            GridTarget::NextMonth => Some(self.show_month(next_month(self.month), MONTH_NEXT)),
            GridTarget::Day(day) => self.show_day(day, cell(day.month(), day)),
            GridTarget::Today => self.show_day(self.today, Some(TODAY_BUTTON)),
        }
    }

    fn show_month(&mut self, month: Month, button: Rect) -> Change {
        self.month = month;
        Change::new(vec![LEFT_COLUMN, LIST_AREA], Some(button))
    }

    fn show_day(&mut self, day: Date, press: Option<Rect>) -> Option<Change> {
        if day == self.selected && day.month() == self.month {
            return None;
        }
        let old = cell(self.month, self.selected);
        let month_changed = day.month() != self.month;
        self.month = day.month();
        self.selected = day;
        self.page = 0;
        if month_changed {
            return Some(Change::new(vec![LEFT_COLUMN, LIST_AREA], press));
        }
        let mut rects = vec![LIST_AREA, TODAY_BUTTON];
        rects.extend(old.into_iter().chain(cell(self.month, day)));
        Some(Change::new(rects, press))
    }

    fn tap_pager(&mut self, target: DayListTarget) -> Change {
        let page = self.day_list().current_page();
        self.page = match target {
            DayListTarget::PrevPage => page.saturating_sub(1),
            DayListTarget::NextPage => page.saturating_add(1),
        };
        Change::new(vec![LIST_AREA], Some(pager_button(target)))
    }

    fn toggle_weather(&mut self) -> Change {
        self.slot.weather_open = !self.slot.weather_open;
        Change::new(vec![SLOT_AREA, WEATHER_BUTTON], None)
    }

    fn tap_slot(&mut self, at: Point) -> Option<Change> {
        let view = self.view();
        let change = Change::new(vec![SLOT_AREA, WEATHER_BUTTON], None);
        if view == SlotView::Weather {
            if !WEATHER_CLOSE.contains(at.x, at.y) {
                return None;
            }
            self.slot.weather_open = false;
            return Some(change);
        }
        let quote = self.slot_input().quote.cloned();
        match hit(view, quote.as_ref(), at.x, at.y)? {
            SlotTarget::OpenBio => self.slot.bio_open = true,
            SlotTarget::CloseBio => self.slot.bio_open = false,
            SlotTarget::OpenPayments => return Some(self.show(Overlay::List { page: 0 })),
            SlotTarget::Skip | SlotTarget::Paid => return self.slot_buttons(at, view),
        }
        Some(change)
    }

    fn slot_buttons(&mut self, at: Point, view: SlotView) -> Option<Change> {
        let SlotView::PaymentCard(index) = view else {
            return None;
        };
        let buttons = (card::SKIP, card::PAID);
        self.pay_buttons(at, buttons, index, (Overlay::None, SLOT_AREA))
    }
}

/// The hash of a frame with a pressed control. A pressed frame needs another hash than the
/// normal frame: the refresh policy skips a frame with the hash of the frame on the panel.
#[must_use]
pub fn press_hash(hash: u64, press: Option<Rect>) -> u64 {
    press.map_or(hash, |r| {
        let bits = (u64::from(r.x.unsigned_abs()) << 32) | u64::from(r.y.unsigned_abs());
        (hash ^ bits).rotate_left(7) ^ 0x9e37_79b9_7f4a_7c15
    })
}
