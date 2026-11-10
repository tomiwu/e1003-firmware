//! Taps on the payment list, the full QR card and the QR card of the slot.

use alloc::vec;

use super::{Action, Change, Mark};
use crate::contract::PayStatus;
use crate::day_list::{DayListTarget, day_list_hit};
use crate::home::Home;
use crate::input::Point;
use crate::layout::{self as l, Rect};
use crate::payment_list::{self as pl, Overlay};
use crate::slot::SLOT;

/// The slot with the line above it.
const SLOT_AREA: Rect = Rect::new(SLOT.x, SLOT.y - 4, SLOT.w, SLOT.h + 4);

impl Home<'_> {
    pub(super) fn tap_overlay(&mut self, at: Point) -> Option<Change> {
        match self.overlay {
            Overlay::None => None,
            Overlay::List { page } => self.tap_list(at, page),
            Overlay::Card { index } => self.tap_card(at, index),
        }
    }

    /// Shows `overlay` in the right column.
    pub(super) fn show(&mut self, overlay: Overlay) -> Change {
        self.overlay = overlay;
        Change::new(vec![pl::AREA], None)
    }

    fn tap_list(&mut self, at: Point, page: usize) -> Option<Change> {
        if pl::BACK.contains(at.x, at.y) {
            let mut change = self.show(Overlay::None);
            change.action = Action::LeaveList;
            return Some(change);
        }
        let next = self.list_target(at, page)?;
        Some(self.show(next))
    }

    fn list_target(&self, at: Point, page: usize) -> Option<Overlay> {
        let row = pl::row_hit(self.payments(), self.today, page, at.x, at.y);
        row.map(|index| Overlay::Card { index })
            .or_else(|| self.list_pager(at, page).map(|page| Overlay::List { page }))
    }

    fn list_pager(&self, at: Point, page: usize) -> Option<usize> {
        let count = pl::pages(self.payments(), self.today);
        let y = at.y - (pl::PAGER.y - l::PAGER.y);
        day_list_hit(at.x, y, page, count).map(|target| match target {
            DayListTarget::PrevPage => page.saturating_sub(1),
            DayListTarget::NextPage => page + 1,
        })
    }

    fn tap_card(&mut self, at: Point, index: usize) -> Option<Change> {
        if pl::BACK.contains(at.x, at.y) {
            return Some(self.show(Overlay::List { page: 0 }));
        }
        let position = self.payment_position(index)?;
        let after = (Overlay::List { page: 0 }, pl::AREA);
        self.pay_buttons(at, (pl::SKIP, pl::PAID), position, after)
    }

    /// The index in the payments of the row `index` of the list.
    fn payment_position(&self, index: usize) -> Option<usize> {
        let row = *pl::ordered(self.payments(), self.today).get(index)?;
        self.payments().iter().position(|p| core::ptr::eq(p, row))
    }

    /// A tap on "skip" or "paid". "Skip" gives the mark at once. "Paid" gives a hold that the
    /// caller must watch. `after` is the overlay and the refresh area after the mark.
    pub(super) fn pay_buttons(
        &mut self,
        at: Point,
        buttons: (Rect, Rect),
        index: usize,
        after: (Overlay, Rect),
    ) -> Option<Change> {
        let (skip, paid) = buttons;
        let mark = |status| Mark {
            index,
            status,
            overlay: after.0,
        };
        if skip.contains(at.x, at.y) {
            self.overlay = after.0;
            let mut change = Change::new(vec![after.1], None);
            change.action = Action::Mark(mark(PayStatus::Skipped));
            return Some(change);
        }
        paid.contains(at.x, at.y).then(|| {
            let mut change = Change::new(vec![], Some(paid));
            change.action = Action::Hold(mark(PayStatus::Paid));
            change
        })
    }

    /// The "paid" hold is done: the view changes as after "skip". The caller sets the status.
    pub fn finish_hold(&mut self, mark: Mark) -> Change {
        let area = if self.overlay == Overlay::None {
            SLOT_AREA
        } else {
            pl::AREA
        };
        self.overlay = mark.overlay;
        let mut change = Change::new(vec![area], None);
        change.action = Action::Mark(mark);
        change
    }
}
