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

use crate::calendar::{next_month, prev_month};
use crate::contract::{Data, Date, Month, PayStatus};
use crate::framebuffer::{Area, HEIGHT, WIDTH};
use crate::home::Home;
use crate::input::{self, Point, RouteInput, Target};
use crate::layout::{self as l, MONTH_NEXT, MONTH_PREV, Rect, TODAY_BUTTON};
use crate::month_grid::{self, GridTarget};
use crate::payment_list::Overlay;
use crate::slot::payment as card;
use crate::slot::{LowerWidgetResetReason, SlotState, SlotTarget, SlotView, hit};
use crate::status::chips;

/// Day list rows (and the header of another day).
const LIST_AREA: Rect = Rect::new(l::RIGHT_X, l::LIST_TOP, l::RIGHT_W, l::LIST_DENSE_H);
/// The month grid with its header and the Today button.
const LEFT_COLUMN: Rect = Rect::new(0, 114, 680, 1290);
pub(super) fn slot_area(home: &Home<'_>) -> Rect {
    home.right_column_layout().lower
}

pub(super) fn weather_close(home: &Home<'_>) -> Rect {
    let content = crate::layout::slot_content_rect(home.right_column_layout().lower);
    Rect::new(content.x + content.w - 88, content.y, 88, 88)
}

/// The part of the home screen that a tap changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewState {
    /// The shown month.
    pub month: Month,
    /// The shown day.
    pub selected: Date,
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

/// The grid cell of a day in the current home layout.
#[must_use]
pub fn grid_cell(home: &Home<'_>, date: Date) -> Option<Rect> {
    if home.due_payment().is_some() {
        return month_grid::week_cell_rect(home.selected, date);
    }
    month_grid::cell_rect(home.month, None, date)
}

impl Home<'_> {
    /// The view part of the screen.
    #[must_use]
    pub fn view_state(&self) -> ViewState {
        ViewState {
            month: self.month,
            selected: self.selected,
            slot: self.slot,
            overlay: self.overlay,
        }
    }

    /// Sets the view part of the screen.
    pub fn set_view(&mut self, view: ViewState) {
        self.month = view.month;
        self.selected = view.selected;
        self.slot = view.slot;
        self.overlay = view.overlay;
    }

    /// True when the view is the main screen: today and the slot in its default state.
    #[must_use]
    pub fn is_main(&self) -> bool {
        self.view_state() == self.main_view()
    }

    fn main_view(&self) -> ViewState {
        ViewState {
            month: self.today.month(),
            selected: self.today,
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
        let input = RouteInput {
            grid: self.grid(),
            slot: slot_area(self),
        };
        match input::route(&input, at)? {
            Target::Grid(t) => self.tap_grid(t),
            Target::Quote => self.tap_quote_chip(),
            Target::Weather => self.select_lower(|slot, i| slot.select_weather(i.0, i.1)),
            Target::Meteogram => self.select_lower(|slot, i| slot.select_meteogram(i.1)),
            Target::Slot(p) => self.tap_slot(p),
        }
    }

    fn tap_grid(&mut self, target: GridTarget) -> Option<Change> {
        match target {
            GridTarget::PrevMonth => Some(self.show_month(prev_month(self.month), MONTH_PREV)),
            GridTarget::NextMonth => Some(self.show_month(next_month(self.month), MONTH_NEXT)),
            GridTarget::Day(day) => self.show_day(day, grid_cell(self, day)),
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
        let old = grid_cell(self, self.selected);
        let month_changed = day.month() != self.month;
        self.month = day.month();
        self.selected = day;
        if month_changed {
            return Some(Change::new(vec![LEFT_COLUMN, LIST_AREA], press));
        }
        let mut rects = vec![LIST_AREA, TODAY_BUTTON];
        rects.extend(old.into_iter().chain(grid_cell(self, day)));
        Some(Change::new(rects, press))
    }

    fn tap_quote_chip(&mut self) -> Option<Change> {
        let before = self.right_column_layout().split;
        if !self.slot.reset_lower_to_quote(LowerWidgetResetReason::Tap) {
            return None;
        }
        Some(Change::new(self.lower_widget_change_rects(before), None))
    }

    /// Applies a status-bar chip choice. `pick` gets `(has_dress, has_weather)` and returns
    /// `true` when the lower widget changed.
    fn select_lower(
        &mut self,
        pick: impl FnOnce(&mut SlotState, (bool, bool)) -> bool,
    ) -> Option<Change> {
        let before = self.right_column_layout().split;
        let input = self.slot_input();
        let has = (input.has_dress, input.has_weather);
        if !pick(&mut self.slot, has) {
            return None;
        }
        Some(Change::new(self.lower_widget_change_rects(before), None))
    }

    fn lower_widget_change_rects(&self, before_split: l::RightColumnSplit) -> Vec<Rect> {
        let col = self.right_column_layout();
        chips::chip_slot_and_list_if_split_changed(before_split, col.list, col.lower, col.split)
    }

    fn tap_slot(&mut self, at: Point) -> Option<Change> {
        let view = self.view();
        let area = self.slot_content();
        let before = self.right_column_layout().split;
        let change = Change::new(self.lower_widget_change_rects(before), None);
        if view == SlotView::Clothes {
            return None;
        }
        if view == SlotView::Weather {
            if !weather_close(self).contains(at.x, at.y) {
                return None;
            }
            let _ = self.slot.reset_lower_to_quote(LowerWidgetResetReason::Tap);
            return Some(Change::new(self.lower_widget_change_rects(before), None));
        }
        let quote = self.slot_input().quote.cloned();
        match hit(view, quote.as_ref(), area, at.x, at.y)? {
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
        let buttons = card::buttons(self.slot_content());
        self.pay_buttons(at, buttons, index, (Overlay::None, slot_area(self)))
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
