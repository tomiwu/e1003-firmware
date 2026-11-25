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
use crate::slot::{LowerWidgetResetReason, SlotState, SlotTarget, SlotView, hit, slot_tap_inert};
use crate::status::chips;

const LIST_AREA: Rect = Rect::new(l::RIGHT_X, l::LIST_TOP, l::RIGHT_W, l::LIST_DENSE_H);
const LEFT_COLUMN: Rect = Rect::new(0, 114, 680, 1290);
pub(super) fn slot_area(home: &Home<'_>) -> Rect {
    home.right_column_layout().lower
}

/// The part of the home screen that a tap changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewState {
    pub month: Month,
    pub selected: Date,
    pub slot: SlotState,
    pub overlay: Overlay,
}

/// A change of one payment status. It lives in the local copy of the data only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub index: usize,
    pub status: PayStatus,
    pub overlay: Overlay,
}

/// What the caller does besides the refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    Mark(Mark),
    Hold(Mark),
    LeaveList,
}

/// What a tap did to the view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Every rectangle that the tap changes.
    pub rects: Vec<Rect>,
    /// The rectangles that the first refresh step draws: the tapped control and the old and new
    /// selection. The second step draws the rest of `rects`.
    pub first: Vec<Rect>,
    pub press: Option<Rect>,
    pub action: Action,
}

impl Change {
    /// A change with no action. The first refresh step draws `press`.
    #[must_use]
    pub fn new(rects: Vec<Rect>, press: Option<Rect>) -> Self {
        Self {
            rects,
            first: press.into_iter().collect(),
            press,
            action: Action::None,
        }
    }

    /// Adds `rects` to the first refresh step.
    #[must_use]
    pub fn with_first(mut self, rects: impl IntoIterator<Item = Rect>) -> Self {
        for r in rects {
            if !self.first.contains(&r) {
                self.first.push(r);
            }
        }
        self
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
            Target::Quote => {
                self.change_lower(|h| h.slot.reset_lower_to_quote(LowerWidgetResetReason::Tap))
            }
            Target::Weather => self.change_lower(|h| {
                let input = h.slot_input();
                h.slot.select_weather(input.has_dress, input.has_weather)
            }),
            Target::Meteogram => self.change_lower(|h| {
                let has_hourly = !h.data.weather_hourly.is_empty();
                h.slot.select_meteogram(has_hourly)
            }),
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
        let cells: Vec<Rect> = old.into_iter().chain(grid_cell(self, day)).collect();
        let mut rects = vec![LIST_AREA, TODAY_BUTTON];
        rects.extend(cells.iter().copied());
        Some(Change::new(rects, press).with_first(cells))
    }

    fn change_lower(&mut self, apply: impl FnOnce(&mut Self) -> bool) -> Option<Change> {
        let before = self.right_column_layout().split;
        apply(self).then(|| {
            Change::new(self.lower_widget_change_rects(before), None)
                .with_first(chips::chip_rects())
        })
    }

    fn lower_widget_change_rects(&self, before_split: l::RightColumnSplit) -> Vec<Rect> {
        let col = self.right_column_layout();
        chips::chip_slot_and_list_if_split_changed(before_split, col.list, col.lower, col.split)
    }

    fn tap_slot(&mut self, at: Point) -> Option<Change> {
        let view = self.view();
        let area = self.slot_content();
        if slot_tap_inert(view) {
            return None;
        }
        match hit(view, area, at.x, at.y)? {
            SlotTarget::OpenPayments => {
                Some(self.show(Overlay::List { page: 0 }).with_first([area]))
            }
            SlotTarget::Skip | SlotTarget::Paid => self.slot_buttons(at, view),
        }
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
