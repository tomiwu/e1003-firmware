#[cfg(test)]
mod tests;

use alloc::format;

use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::calendar::month_name;
use crate::clock::{self, DateTime};
use crate::day_list::weekday_name;
use crate::framebuffer::{FrameBuffer, WIDTH};
use crate::idle_dot::draw_dot;
use crate::layout::Rect;
use crate::status::{StatusIcons, StatusInput, draw_status, fnv1a, fnv1a_from, status_icons};
use crate::text::{self, Align, FontId};

pub const MESSAGE: &str = "Brak połączenia / brak danych";

const CENTRE_Y: i32 = 702;
const MESSAGE_Y: i32 = CENTRE_Y + 120;
const TIME_Y: i32 = CENTRE_Y + 20;
const DATE_Y: i32 = CENTRE_Y - 60;

/// Inputs of the offline screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfflineView {
    pub utc: Option<DateTime>,
    pub offline: bool,
    pub dot: bool,
    pub battery: Option<u8>,
}

impl OfflineView {
    /// Status icons for the top bar.
    #[must_use]
    pub fn icons(self) -> StatusIcons {
        status_icons(StatusInput {
            offline: self.offline,
            data_age_s: None,
            battery: self.battery,
        })
    }

    /// FNV-1a hash of what the screen shows. The dot is not in it.
    #[must_use]
    pub fn state_hash(self) -> u64 {
        let mut h = fnv1a(b"offline screen");
        h = fnv1a_from(h, &[u8::from(self.offline)]);
        if let Some(utc) = self.utc {
            h = fnv1a_from(h, &clock::to_unix(utc).to_le_bytes());
        }
        h
    }
}

/// Clears the full panel, draws the chrome and the centred offline message.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, view: OfflineView) {
    let _ = fb.clear(Gray4::WHITE);
    draw_chrome(fb, view);
    if let Some(utc) = view.utc {
        let local = clock::to_local(utc);
        draw_date(fb, local.date);
        draw_time(fb, local.time);
    }
    draw_message(fb);
}

fn draw_chrome<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, view: OfflineView) {
    let _ = fb.fill_solid(
        &Rect::new(0, 110, i32::from(WIDTH), 4).rectangle(),
        Gray4::BLACK,
    );
    draw_dot(fb, view.dot);
    draw_status(fb, view.icons(), view.battery);
}

fn draw_date<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, date: crate::contract::Date) {
    let label = format!(
        "{} {}, {}",
        weekday_name(date),
        date.day,
        month_name(date.month())
    );
    draw_centred(fb, FontId::DayHeader, DATE_Y, &label);
}

fn draw_time<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, time: crate::contract::Time) {
    let label = format!("{:02}:{:02}", time.hour, time.minute);
    draw_centred(fb, FontId::MonthTitle, TIME_Y, &label);
}

fn draw_message<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    draw_centred(fb, FontId::EventTitle, MESSAGE_Y, MESSAGE);
}

fn draw_centred<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    baseline_y: i32,
    label: &str,
) {
    let cx = i32::from(WIDTH) / 2;
    text::draw_text(
        fb,
        font,
        Point::new(cx, text::centre_baseline(font, baseline_y)),
        Align::Center,
        Gray4::BLACK,
        label,
    );
}
