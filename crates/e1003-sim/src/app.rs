//! The app state machine (UI spec v6.0, section 8): a tap changes the state and gives the
//! refresh that the panel needs.

use e1003_core::calendar::{first_weekday, next_month, prev_month};
use e1003_core::contract::{Data, Date, Month, PayStatus, Time};
use e1003_core::framebuffer::{Area, HEIGHT, WIDTH};
use e1003_core::input::{RouteInput, Target};
use e1003_core::layout::{self as l, Rect};
use e1003_core::month_grid::GridTarget;
use e1003_core::payment_list as pl;
use e1003_core::slot::{SLOT, SlotState, SlotTarget, SlotView, hit};
use embedded_graphics_core::geometry::Point;

use crate::screen::Scene;

/// Hold time of the "paid" button in ms (spec 6.6).
pub const HOLD_MS: u32 = 1000;
/// Partial refreshes in a row, then a full refresh (spec 9).
pub const MAX_PARTIAL: u8 = 5;

/// The right column state: the main view, the payment list, or the full QR card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// Day list and slot.
    None,
    /// The payment list on `page`.
    List {
        /// Page, from 0.
        page: usize,
    },
    /// The full QR card of the payment `index` in [`pl::ordered`].
    Card {
        /// Index in the ordered list.
        index: usize,
    },
}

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
    /// Day list page.
    pub page: u8,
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

const LIST_AREA: Rect = Rect::new(l::RIGHT_X, 114, l::RIGHT_W, 774);
const SLOT_AREA: Rect = Rect::new(SLOT.x, SLOT.y - 4, SLOT.w, SLOT.h + 4);
const LEFT_COLUMN: Rect = Rect::new(0, 114, 680, 1290);
const RIGHT_COLUMN: Rect = pl::AREA;
const CLOSE: Rect = Rect::new(SLOT.x + SLOT.w - 88, SLOT.y, 88, 88);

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

/// The grid cell of a day (89 x 152).
fn cell(month: Month, date: Date) -> Option<Rect> {
    (date.month() == month).then(|| {
        let index = i32::from(first_weekday(month)) + i32::from(date.day) - 1;
        let (row, col) = (index / 7, index % 7);
        Rect::new(
            l::GRID_X + col * l::CELL_W,
            l::GRID_Y + row * l::CELL_H,
            l::CELL_W,
            l::CELL_H,
        )
    })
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
            page: 0,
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
            page: self.page,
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

    fn tap_main(&mut self, tap: Tap) -> Option<Plan> {
        let scene = self.scene();
        let list = scene.day_list();
        let input = RouteInput {
            grid: scene.grid(),
            page: usize::from(list.current_page()),
            pages: list.pages().len(),
        };
        match e1003_core::input::route(&input, e1003_core::input::Point { x: tap.x, y: tap.y })? {
            Target::Grid(g) => self.grid(g),
            Target::DayList(t) => Some(self.pager(t)),
            Target::Weather => {
                self.slot.weather_open = !self.slot.weather_open;
                Some(Plan::Partial(vec![SLOT_AREA, l::WEATHER_BUTTON]))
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
        let cells = [cell(old.0, old.1), cell(self.month, self.selected)];
        let mut rects = vec![LIST_AREA, l::TODAY_BUTTON];
        rects.extend(cells.into_iter().flatten());
        Some(Plan::Partial(rects))
    }

    fn select(&mut self, day: Date) {
        self.selected = day;
        self.page = 0;
    }

    fn set_month(&mut self, month: Month) -> Plan {
        self.month = month;
        Plan::Partial(vec![LEFT_COLUMN, LIST_AREA])
    }

    fn pager(&mut self, target: e1003_core::day_list::DayListTarget) -> Plan {
        use e1003_core::day_list::DayListTarget::{NextPage, PrevPage};
        let page = self.scene().day_list().current_page();
        self.page = match target {
            PrevPage => page.saturating_sub(1),
            NextPage => page + 1,
        };
        Plan::Partial(vec![LIST_AREA])
    }

    fn slot_tap(&mut self, at: Point, hold: Option<u32>) -> Option<Plan> {
        let scene = self.scene();
        let view = scene.view();
        if view == SlotView::Weather {
            return CLOSE.contains(at.x, at.y).then(|| {
                self.slot.weather_open = false;
                Plan::Partial(vec![SLOT_AREA, l::WEATHER_BUTTON])
            });
        }
        let quote = scene.slot_input().quote.cloned();
        let target = hit(view, quote.as_ref(), at.x, at.y)?;
        let long = hold.is_some_and(|ms| ms >= HOLD_MS);
        match target {
            SlotTarget::OpenBio => self.slot.bio_open = true,
            SlotTarget::CloseBio => self.slot.bio_open = false,
            SlotTarget::OpenPayments => return Some(self.show(Overlay::List { page: 0 })),
            SlotTarget::Skip => self.set_status(view, PayStatus::Skipped),
            SlotTarget::Paid if long => self.set_status(view, PayStatus::Paid),
            SlotTarget::Paid => return None,
        }
        Some(Plan::Partial(vec![SLOT_AREA]))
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
        let pager = e1003_core::day_list::day_list_hit(
            tap.x,
            tap.y - (pl::PAGER.y - l::PAGER.y),
            page,
            count,
        )?;
        let next = match pager {
            e1003_core::day_list::DayListTarget::PrevPage => page - 1,
            e1003_core::day_list::DayListTarget::NextPage => page + 1,
        };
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
