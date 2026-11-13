//! The app state machine (UI spec v6.0, section 8): a tap changes the state and gives the
//! refresh that the panel needs.

use e1003_core::calendar::{next_month, prev_month};
use e1003_core::contract::{Data, Date, Month, PayStatus, Time};
use e1003_core::framebuffer::Area;
use e1003_core::input::{RouteInput, Target};
use e1003_core::layout::{self as l, Rect};
use e1003_core::month_grid::GridTarget;
use e1003_core::payment_list as pl;
use e1003_core::slot::{LowerWidgetResetReason, SlotState, SlotTarget, SlotView, hit};
use embedded_graphics_core::geometry::Point;

use crate::screen::Scene;

pub use e1003_core::input::HOLD_MS;
/// Partial refreshes in a row, then a full refresh (spec 9).
pub const MAX_PARTIAL: u8 = 5;

pub use e1003_core::payment_list::Overlay;

/// One touch of a tap script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tap {
    /// Screen x.
    pub x: i32,
    /// Screen y.
    pub y: i32,
    /// Hold time in ms, if the finger stays down.
    pub hold_ms: Option<u32>,
}

impl Tap {
    /// A short tap.
    #[must_use]
    pub const fn at(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            hold_ms: None,
        }
    }

    /// A touch that stays for `ms`.
    #[must_use]
    pub const fn hold(x: i32, y: i32, ms: u32) -> Self {
        Self {
            x,
            y,
            hold_ms: Some(ms),
        }
    }
}

/// What the panel refreshes after a tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refresh {
    /// All pixels.
    Full,
    /// Only these rectangles.
    Partial(Vec<Area>),
}

/// The app state.
#[derive(Debug, Clone)]
pub struct App {
    /// The data of the month.
    pub data: Data,
    /// Today.
    pub today: Date,
    /// Local time now.
    pub now: Time,
    /// The shown month.
    pub month: Month,
    /// The shown day.
    pub selected: Date,
    /// Slot state.
    pub slot: SlotState,
    /// The right column overlay.
    pub overlay: Overlay,
    partials: u8,
}

/// What a touch needs from the panel.
#[derive(Debug)]
enum Plan {
    Full,
    Partial(Vec<Rect>),
}

const LIST_AREA: Rect = Rect::new(l::RIGHT_X, l::LIST_TOP, l::RIGHT_W, l::LIST_DENSE_H);
const LEFT_COLUMN: Rect = Rect::new(0, 114, 680, 1290);
const RIGHT_COLUMN: Rect = pl::AREA;

fn slot_touch(home: &e1003_core::home::Home<'_>) -> Rect {
    home.right_column_layout().lower
}

fn slot_content(home: &e1003_core::home::Home<'_>) -> Rect {
    home.slot_content()
}

fn weather_close(home: &e1003_core::home::Home<'_>) -> Rect {
    let content = slot_content(home);
    Rect::new(content.x + content.w - 88, content.y, 88, 88)
}

/// The panel area of a rectangle: x edges aligned to 4 px, inside the frame.
#[must_use]
pub fn area(r: Rect) -> Area {
    e1003_core::home::area(r)
}

/// The grid cell of a day in the current layout.
fn cell(app: &App, date: Date) -> Option<Rect> {
    let scene = app.scene();
    let home = scene.home();
    e1003_core::home::grid_cell(&home, date)
}

impl App {
    /// A new app on today.
    #[must_use]
    pub fn new(data: Data, today: Date, now: Time) -> Self {
        Self {
            month: data.month,
            data,
            today,
            now,
            selected: today,
            slot: SlotState::default(),
            overlay: Overlay::None,
            partials: 0,
        }
    }

    /// The scene to render.
    #[must_use]
    pub fn scene(&self) -> Scene<'_> {
        Scene {
            data: &self.data,
            today: self.today,
            now: self.now,
            month: self.month,
            selected: self.selected,
            slot: self.slot,
            overlay: self.overlay,
        }
    }

    /// Handles one touch. `None` when the touch does nothing. After a full refresh the
    /// partial counter is 0; after [`MAX_PARTIAL`] partial refreshes the next one is full.
    pub fn tap(&mut self, tap: Tap) -> Option<Refresh> {
        let rects = match self.overlay {
            Overlay::None => self.tap_main(tap),
            Overlay::List { page } => self.tap_list(tap, page),
            Overlay::Card { index } => self.tap_card(tap, index),
        }?;
        Some(self.plan(rects))
    }

    fn plan(&mut self, plan: Plan) -> Refresh {
        match plan {
            Plan::Partial(rects) if self.partials < MAX_PARTIAL => {
                self.partials += 1;
                Refresh::Partial(rects.into_iter().map(area).collect())
            }
            _ => {
                self.partials = 0;
                Refresh::Full
            }
        }
    }

    /// Partial repaint for chips, slot and list stack when the column split changes.
    fn plan_lower_widget_repaint(&self, before_split: l::RightColumnSplit) -> Plan {
        let col = self.scene().home().right_column_layout();
        Plan::Partial(
            e1003_core::status::chips::chip_slot_and_list_if_split_changed(
                before_split,
                col.list,
                col.lower,
                col.split,
            ),
        )
    }

    fn tap_main(&mut self, tap: Tap) -> Option<Plan> {
        let (target, has_weather, has_dress) = {
            let scene = self.scene();
            let home = scene.home();
            let touch = slot_touch(&home);
            let slot_input = scene.slot_input();
            let input = RouteInput {
                grid: scene.grid(),
                slot: touch,
            };
            let at = e1003_core::input::Point { x: tap.x, y: tap.y };
            let target = e1003_core::input::route(&input, at)?;
            (target, slot_input.has_weather, slot_input.has_dress)
        };
        match target {
            Target::Grid(g) => self.grid(g),
            Target::Quote => {
                let before = self.scene().home().right_column_layout().split;
                if !self.slot.reset_lower_to_quote(LowerWidgetResetReason::Tap) {
                    return None;
                }
                Some(self.plan_lower_widget_repaint(before))
            }
            Target::Weather => {
                let before = self.scene().home().right_column_layout().split;
                if !self.slot.select_weather(has_dress, has_weather) {
                    return None;
                }
                Some(self.plan_lower_widget_repaint(before))
            }
            Target::Meteogram => {
                let before = self.scene().home().right_column_layout().split;
                if !self.slot.select_meteogram(has_weather) {
                    return None;
                }
                Some(self.plan_lower_widget_repaint(before))
            }
            Target::Slot(at) => self.slot_tap(Point::new(at.x, at.y), tap.hold_ms),
        }
    }

    fn grid(&mut self, target: GridTarget) -> Option<Plan> {
        let old = (self.month, self.selected);
        match target {
            GridTarget::Day(d) if d != self.selected => self.select(d),
            GridTarget::Today if old != (self.today.month(), self.today) => {
                self.month = self.today.month();
                self.select(self.today);
            }
            GridTarget::PrevMonth => return Some(self.set_month(prev_month(self.month))),
            GridTarget::NextMonth => return Some(self.set_month(next_month(self.month))),
            _ => return None,
        }
        if old.0 != self.month {
            return Some(Plan::Partial(vec![LEFT_COLUMN, LIST_AREA]));
        }
        let cells = [cell(self, old.1), cell(self, self.selected)];
        let mut rects = vec![LIST_AREA, l::TODAY_BUTTON];
        rects.extend(cells.into_iter().flatten());
        Some(Plan::Partial(rects))
    }

    fn select(&mut self, day: Date) {
        self.selected = day;
    }

    fn set_month(&mut self, month: Month) -> Plan {
        self.month = month;
        Plan::Partial(vec![LEFT_COLUMN, LIST_AREA])
    }

    fn slot_tap(&mut self, at: Point, hold: Option<u32>) -> Option<Plan> {
        let (view, area, touch, close_rect, quote) = {
            let scene = self.scene();
            let home = scene.home();
            (
                scene.view(),
                slot_content(&home),
                slot_touch(&home),
                weather_close(&home),
                scene.slot_input().quote.cloned(),
            )
        };
        if view == SlotView::Weather {
            return close_rect.contains(at.x, at.y).then(|| {
                let before = self.scene().home().right_column_layout().split;
                let _ = self.slot.reset_lower_to_quote(LowerWidgetResetReason::Tap);
                self.plan_lower_widget_repaint(before)
            });
        }
        let target = hit(view, quote.as_ref(), area, at.x, at.y)?;
        let long = hold.is_some_and(|ms| ms >= HOLD_MS);
        match target {
            SlotTarget::OpenBio => self.slot.bio_open = true,
            SlotTarget::CloseBio => self.slot.bio_open = false,
            SlotTarget::OpenPayments => return Some(self.show(Overlay::List { page: 0 })),
            SlotTarget::Skip => self.set_status(view, PayStatus::Skipped),
            SlotTarget::Paid if long => self.set_status(view, PayStatus::Paid),
            SlotTarget::Paid => return None,
        }
        Some(Plan::Partial(vec![touch]))
    }

    fn set_status(&mut self, view: SlotView, status: PayStatus) {
        let SlotView::PaymentCard(i) = view else {
            return;
        };
        let items = self.data.widgets.as_mut().and_then(|w| w.payments.as_mut());
        if let Some(p) = items.and_then(|items| items.get_mut(i)) {
            p.status = status;
        }
    }

    fn show(&mut self, overlay: Overlay) -> Plan {
        self.overlay = overlay;
        Plan::Partial(vec![RIGHT_COLUMN])
    }

    fn payments(&self) -> &[e1003_core::contract::Payment] {
        let widgets = self.data.widgets.as_ref();
        widgets.and_then(|w| w.payments.as_deref()).unwrap_or(&[])
    }

    fn tap_list(&mut self, tap: Tap, page: usize) -> Option<Plan> {
        if pl::BACK.contains(tap.x, tap.y) {
            self.overlay = Overlay::None;
            return Some(Plan::Full);
        }
        let count = pl::pages(self.payments(), self.today);
        if let Some(index) = pl::row_hit(self.payments(), self.today, page, tap.x, tap.y) {
            return Some(self.show(Overlay::Card { index }));
        }
        let next = pl::pager_hit(page, count, tap.x, tap.y)?;
        Some(self.show(Overlay::List { page: next }))
    }

    fn tap_card(&mut self, tap: Tap, index: usize) -> Option<Plan> {
        let held = tap.hold_ms.is_some_and(|ms| ms >= HOLD_MS);
        let status = if pl::SKIP.contains(tap.x, tap.y) {
            PayStatus::Skipped
        } else if pl::PAID.contains(tap.x, tap.y) && held {
            PayStatus::Paid
        } else if pl::BACK.contains(tap.x, tap.y) {
            return Some(self.show(Overlay::List { page: 0 }));
        } else {
            return None;
        };
        let today = self.today;
        let list = pl::ordered(self.payments(), today);
        let key = list.get(index).map(|p| (p.title.clone(), p.due))?;
        let items = self.data.widgets.as_mut().and_then(|w| w.payments.as_mut());
        let found = items.and_then(|v| v.iter_mut().find(|p| (p.title.clone(), p.due) == key));
        found?.status = status;
        Some(self.show(Overlay::List { page: 0 }))
    }
}
