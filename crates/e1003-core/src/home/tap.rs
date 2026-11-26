use alloc::vec::Vec;

use crate::framebuffer::{Area, FrameBuffer};
use crate::idle_dot::draw_dot;
use crate::layout::{ACTIVITY_DOT, Rect};
use crate::payment_list::Overlay;

use super::{DrawPart, Home, invert, nav};

const LEFT_END: u16 = 680;

/// The part of the frame that a tap draws again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TapScope {
    Frame,
    RightColumn,
    Lower,
}

/// The panel areas of the tap feedback (issue 335): the touched element and the corner dot.
#[must_use]
pub fn feedback_areas(touched: &[Rect]) -> Vec<Area> {
    touched
        .iter()
        .chain([&ACTIVITY_DOT])
        .copied()
        .map(nav::area)
        .collect()
}

impl Home<'_> {
    /// The tap feedback frame (issue 335): `fb` is a copy of the frame on the panel. The
    /// touched element is inverted and the corner dot follows [`Home::dot`]. Nothing else
    /// changes, so the old content stays on the screen until the final frame.
    pub fn draw_feedback<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        touched: &[Rect],
    ) {
        for r in touched {
            invert(fb, *r);
        }
        draw_dot(fb, self.dot);
    }

    /// The smallest draw that covers `regions` (the rectangles of [`Home::tap`]).
    #[must_use]
    pub fn tap_scope(&self, regions: &[Area]) -> TapScope {
        let list = nav::area(self.right_column_layout().list);
        if regions.iter().any(|r| r.x < LEFT_END) {
            TapScope::Frame
        } else if self.overlay != Overlay::None || regions.iter().any(|r| overlaps(*r, list)) {
            TapScope::RightColumn
        } else {
            TapScope::Lower
        }
    }

    /// Draws the home screen and calls `mark` after the chrome, the day list and the lower
    /// widget, in this order. The firmware times the parts with it.
    ///
    /// `None` draws the whole frame. `Some(regions)` draws the [`TapScope`] of the regions:
    /// `fb` must be a copy of the frame on the panel.
    pub fn draw_marked<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        regions: Option<&[Area]>,
        mark: &mut dyn FnMut(DrawPart),
    ) {
        let scope = regions.map_or(TapScope::Frame, |r| self.tap_scope(r));
        if scope == TapScope::Frame {
            self.draw_base(fb);
        } else {
            self.draw_chrome(fb);
        }
        mark(DrawPart::Chrome);
        if scope == TapScope::Lower {
            mark(DrawPart::List);
            self.draw_lower(fb, self.right_column_layout().lower);
            mark(DrawPart::Lower);
        } else {
            self.draw_main_marked(fb, mark);
        }
    }
}

fn overlaps(a: Area, b: Area) -> bool {
    let end = |start: u16, len: u16| u32::from(start) + u32::from(len);
    u32::from(a.x) < end(b.x, b.w)
        && u32::from(b.x) < end(a.x, a.w)
        && u32::from(a.y) < end(b.y, b.h)
        && u32::from(b.y) < end(a.y, a.h)
}
