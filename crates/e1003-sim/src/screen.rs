//! The full screen (1872 x 1404) from the app state: the left column, the top bar, the day
//! list and the info slot, or the payment list and the full QR card (UI spec v6.0, section 3).

use e1003_core::contract::{Data, Date, Payment, Time};
use e1003_core::day_list::DayListView;
use e1003_core::framebuffer::FrameBuffer;
use e1003_core::icons::{self, Icon, Style};
use e1003_core::idle_dot::draw_dot;
use e1003_core::layout::{Rect, WEATHER_BUTTON};
use e1003_core::meteogram::draw_meteogram;
use e1003_core::month_grid::MonthGridView;
use e1003_core::payment_list::{self, draw_full_card, draw_list};
use e1003_core::slot::{SLOT, SlotInput, SlotState, SlotView, draw_slot, slot_view};
use e1003_core::status::{StatusIcons, draw_status};
use e1003_core::weather_now::draw_weather_now;
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::app::Overlay;

/// Grey 170: the vertical divider.
const DIVIDER: Gray4 = Gray4::new(10);
/// Battery charge on every simulated screen.
pub const BATTERY_PERCENT: u8 = 80;

/// What the screen shows. [`crate::app::App`] owns the values.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// The data of the month.
    pub data: &'a Data,
    /// Today.
    pub today: Date,
    /// Local time now.
    pub now: Time,
    /// The shown month.
    pub month: e1003_core::contract::Month,
    /// The shown day.
    pub selected: Date,
    /// Day list page.
    pub page: u8,
    /// Slot user state.
    pub slot: SlotState,
    /// List or card over the right column.
    pub overlay: Overlay,
}

impl Scene<'_> {
    fn payments(&self) -> &[Payment] {
        self.data
            .widgets
            .as_ref()
            .and_then(|w| w.payments.as_deref())
            .unwrap_or(&[])
    }

    /// The input of the slot view picker.
    #[must_use]
    pub fn slot_input(&self) -> SlotInput<'_> {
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
    pub fn day_list(&self) -> DayListView<'_> {
        DayListView {
            day: self.selected,
            today: self.today,
            now: self.now,
            events: &self.data.events,
            page: self.page,
        }
    }

    /// Renders the whole screen on a new frame.
    #[must_use]
    pub fn render(&self) -> FrameBuffer<Box<[u8]>> {
        let mut fb = FrameBuffer::new_boxed();
        let _ = fb.clear(Gray4::WHITE);
        self.grid().draw(&mut fb);
        draw_chrome(&mut fb, self.data);
        match self.overlay {
            Overlay::None => self.draw_main(&mut fb),
            Overlay::List { page } => {
                draw_list(&mut fb, self.payments(), self.today, page);
            }
            Overlay::Card { index } => self.draw_card(&mut fb, index),
        }
        fb
    }

    fn draw_card(&self, fb: &mut FrameBuffer<Box<[u8]>>, index: usize) {
        let list = payment_list::ordered(self.payments(), self.today);
        if let Some(p) = list.get(index) {
            draw_full_card(fb, p, self.today);
        }
    }

    fn draw_main(&self, fb: &mut FrameBuffer<Box<[u8]>>) {
        self.day_list().draw(fb);
        let view = self.view();
        let input = self.slot_input();
        draw_slot(fb, view, &input, 0);
        if view == SlotView::Weather {
            draw_weather_slot(fb, self.data);
            if self.slot.weather_open {
                invert(fb, WEATHER_BUTTON);
            }
        }
    }
}

/// The top bar, the divider, the dot, the weather button and the status icons.
fn draw_chrome(fb: &mut FrameBuffer<Box<[u8]>>, data: &Data) {
    let divider = Rect::new(680, 114, 2, 1290);
    let _ = fb.fill_solid(&divider.rectangle(), DIVIDER);
    let line = Rect::new(682, 110, 1190, 4);
    let _ = fb.fill_solid(&line.rectangle(), Gray4::BLACK);
    draw_dot(fb, true);
    draw_weather_now(fb, data.weather_now);
    let icons = StatusIcons {
        stale: data.stale,
        ..StatusIcons::default()
    };
    let _ = draw_status(fb, icons, Some(BATTERY_PERCENT));
}

/// The weather slot: the chart and the close button.
fn draw_weather_slot(fb: &mut FrameBuffer<Box<[u8]>>, data: &Data) {
    draw_meteogram(fb, &data.weather_hourly);
    let close = Point::new(SLOT.x + SLOT.w - 88 + 18, SLOT.y + 18);
    let _ = icons::draw(fb, Icon::Close, close, 52, Style::NORMAL);
}

/// Swaps black and white in the rectangle (the active weather button, spec 3.1).
fn invert(fb: &mut FrameBuffer<Box<[u8]>>, area: Rect) {
    let pixels: Vec<Pixel<Gray4>> = (area.y..area.y + area.h)
        .flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let level = fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)?;
            Some(Pixel(Point::new(x, y), Gray4::new(15 - level.luma())))
        })
        .collect();
    let _ = fb.draw_iter(pixels);
}
