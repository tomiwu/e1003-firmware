//! The home screen (UI spec v6.0, section 3): the month grid, the top bar, the day list, the
//! status icons, the activity dot and the info slot. The firmware and the simulator call the
//! same code. Overlays (payment list, QR card) belong to the caller.

mod nav;
#[cfg(test)]
mod tests;

use alloc::boxed::Box;
use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::clock::{self, DateTime};
use crate::contract::{Data, Date, Month, Payment, Time};
use crate::day_list::DayListView;
use crate::framebuffer::FrameBuffer;
use crate::icons::{self, Icon, Style};
use crate::idle_dot::draw_dot;
use crate::layout::{Rect, WEATHER_BUTTON};
use crate::meteogram::draw_meteogram;
use crate::month_grid::MonthGridView;
use crate::slot::{SLOT, SlotInput, SlotState, SlotView, draw_slot, slot_view};
use crate::status::{AppState, StatusIcons, StatusInput, draw_status, state_hash, status_icons};
use crate::weather_now::draw_weather_now;

pub use nav::{Change, ViewState, area, press_hash};

/// Grey 170: the vertical divider.
const DIVIDER: Gray4 = Gray4::new(10);

/// What the home screen shows. The caller owns the values.
#[derive(Debug, Clone, Copy)]
pub struct Home<'a> {
    /// The data of the month.
    pub data: &'a Data,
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
    /// Slot user state.
    pub slot: SlotState,
    /// The offline and stale icons.
    pub icons: StatusIcons,
    /// Battery charge in percent, when known.
    pub battery: Option<u8>,
    /// The activity dot is on.
    pub dot: bool,
}

/// What a wake needs to build the home screen.
#[derive(Debug, Clone, Copy)]
pub struct BootView {
    /// Now, in UTC.
    pub utc: DateTime,
    /// Unix time of the last good fetch.
    pub last_good: u64,
    /// No network now.
    pub offline: bool,
    /// The activity dot is on.
    pub dot: bool,
}

impl<'a> Home<'a> {
    /// The home screen of a wake: today is selected, page 0, the slot in its default state.
    /// The battery is not known at boot, so no battery icon shows.
    #[must_use]
    pub fn at_boot(data: &'a Data, view: &BootView) -> Self {
        let local = clock::to_local(view.utc);
        let age = clock::to_unix(view.utc).saturating_sub(view.last_good);
        let mut icons = status_icons(StatusInput {
            offline: view.offline,
            data_age_s: Some(i64::try_from(age).unwrap_or(i64::MAX)),
            battery: None,
        });
        icons.stale |= data.stale;
        Self {
            data,
            today: local.date,
            now: local.time,
            month: local.date.month(),
            selected: local.date,
            page: 0,
            slot: SlotState::default(),
            icons,
            battery: None,
            dot: view.dot,
        }
    }

    /// The hash of what the screen shows (the dot is not in it). `data_hash` is the hash of
    /// the body of the data.
    #[must_use]
    pub fn state_hash(&self, data_hash: u64) -> u64 {
        state_hash(&AppState {
            month: self.month,
            today: self.today,
            selected: self.selected,
            page: self.page,
            data_hash,
            icons: self.icons,
            battery: self.battery,
        })
    }

    /// The payments of the contract.
    #[must_use]
    pub fn payments(&self) -> &'a [Payment] {
        self.data
            .widgets
            .as_ref()
            .and_then(|w| w.payments.as_deref())
            .unwrap_or(&[])
    }

    /// The input of the slot view picker.
    #[must_use]
    pub fn slot_input(&self) -> SlotInput<'a> {
        SlotInput {
            today: self.today,
            payments: self.payments(),
            quote: self.data.widgets.as_ref().and_then(|w| w.quote.as_ref()),
            has_weather: !self.data.weather_hourly.is_empty(),
        }
    }

    /// The slot view now.
    #[must_use]
    pub fn view(&self) -> SlotView {
        slot_view(&self.slot_input(), self.slot)
    }

    /// The month grid view.
    #[must_use]
    pub fn grid(&self) -> MonthGridView {
        MonthGridView::new(self.month, self.today, self.selected)
    }

    /// The day list view.
    #[must_use]
    pub fn day_list(&self) -> DayListView<'a> {
        DayListView {
            day: self.selected,
            today: self.today,
            now: self.now,
            events: &self.data.events,
            page: self.page,
        }
    }

    /// Renders the whole home screen on a new frame.
    #[must_use]
    pub fn render(&self) -> FrameBuffer<Box<[u8]>> {
        let mut fb = FrameBuffer::new_boxed();
        self.draw_base(&mut fb);
        self.draw_main(&mut fb);
        fb
    }

    /// Clears the frame, then paints the left column and the chrome.
    pub fn draw_base<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let _ = fb.clear(Gray4::WHITE);
        self.grid().draw(fb);
        self.draw_chrome(fb);
    }

    /// The top bar, the divider, the dot, the weather button and the status icons.
    pub fn draw_chrome<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let _ = fb.fill_solid(&Rect::new(680, 114, 2, 1290).rectangle(), DIVIDER);
        let _ = fb.fill_solid(&Rect::new(682, 110, 1190, 4).rectangle(), Gray4::BLACK);
        draw_dot(fb, self.dot);
        draw_weather_now(fb, self.data.weather_now);
        let _ = draw_status(fb, self.icons, self.battery);
    }

    /// The right column: the day list and the info slot.
    pub fn draw_main<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        self.day_list().draw(fb);
        let view = self.view();
        draw_slot(fb, view, &self.slot_input(), 0);
        if view == SlotView::Weather {
            draw_meteogram(fb, &self.data.weather_hourly);
            let close = Point::new(SLOT.x + SLOT.w - 88 + 18, SLOT.y + 18);
            let _ = icons::draw(fb, Icon::Close, close, 52, Style::NORMAL);
            if self.slot.weather_open {
                invert(fb, WEATHER_BUTTON);
            }
        }
    }
}

/// Swaps black and white in the rectangle (the active weather button, spec 3.1, and a pressed
/// control).
pub fn invert<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, area: Rect) {
    let pixels: Vec<Pixel<Gray4>> = (area.y..area.y + area.h)
        .flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let level = fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)?;
            Some(Pixel(Point::new(x, y), Gray4::new(15 - level.luma())))
        })
        .collect();
    let _ = fb.draw_iter(pixels);
}
