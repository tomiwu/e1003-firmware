use alloc::vec;

use super::slot_area;
use super::{Action, Change, Mark};
use crate::contract::PayStatus;
use crate::home::Home;
use crate::input::Point;
use crate::layout::Rect;
use crate::payment_list::{self as pl, Overlay};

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
            let mut change = self.show(Overlay::None).with_first([pl::BACK]);
            change.action = Action::LeaveList;
            return Some(change);
        }
        let next = self.list_target(at, page)?;
        let tapped = self.tapped_control(at, page);
        Some(self.show(next).with_first(tapped))
    }

    fn tapped_control(&self, at: Point, page: usize) -> Option<Rect> {
        let row = pl::row_hit(self.payments(), self.today, page, at.x, at.y);
        row.map(|index| {
            let top = pl::AREA.y + pl::HEADER_H;
            let line = i32::try_from(index.saturating_sub(page * pl::ROWS)).unwrap_or(0);
            Rect::new(pl::AREA.x, top + line * pl::ROW_H, pl::AREA.w, pl::ROW_H)
        })
        .or_else(|| pl::PAGER.contains(at.x, at.y).then_some(pl::PAGER))
    }

    fn list_target(&self, at: Point, page: usize) -> Option<Overlay> {
        let row = pl::row_hit(self.payments(), self.today, page, at.x, at.y);
        row.map(|index| Overlay::Card { index })
            .or_else(|| self.list_pager(at, page).map(|page| Overlay::List { page }))
    }

    fn list_pager(&self, at: Point, page: usize) -> Option<usize> {
        let count = pl::pages(self.payments(), self.today);
        pl::pager_hit(page, count, at.x, at.y)
    }

    fn tap_card(&mut self, at: Point, index: usize) -> Option<Change> {
        if pl::BACK.contains(at.x, at.y) {
            return Some(self.show(Overlay::List { page: 0 }).with_first([pl::BACK]));
        }
        let position = self.payment_position(index)?;
        let after = (Overlay::List { page: 0 }, pl::AREA);
        self.pay_buttons(at, (pl::SKIP, pl::PAID), position, after)
    }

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
        if !self.local_buttons() {
            return None;
        }
        let (skip, paid) = buttons;
        let mark = |status| Mark {
            index,
            status,
            overlay: after.0,
        };
        if skip.contains(at.x, at.y) {
            self.overlay = after.0;
            let mut change = Change::new(vec![after.1], None).with_first([skip]);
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
            slot_area(self)
        } else {
            pl::AREA
        };
        self.overlay = mark.overlay;
        let mut change = Change::new(vec![area], None);
        change.action = Action::Mark(mark);
        change
    }
}
