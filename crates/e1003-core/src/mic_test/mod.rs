//! Microphone test build: button pins and on-panel state screens (issue 300).
//!
//! The firmware draws these screens; the host checks the pin map and golden PNGs in
//! `e1003-sim`.

#[cfg(test)]
mod tests;

use alloc::format;

use crate::framebuffer::{Area, FrameBuffer, WIDTH};
use crate::layout::Rect;
use crate::text::{self, Align, FontId};
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

/// Green Refresh button (active low).
pub const BUTTON_REFRESH: u8 = 3;
/// Right white button (active low); deep-sleep wake and mic-test record.
pub const BUTTON_RIGHT: u8 = 4;
/// Left white button (active low).
pub const BUTTON_LEFT: u8 = 5;

/// Large body text for state messages.
const BODY_FONT: FontId = FontId::MonthTitle;
/// Result statistics.
const STAT_FONT: FontId = FontId::CardTitleFull;

/// Centre column baseline for one-line states.
const STATE_Y: i32 = 702;
/// Partial-refresh band for the recording line (issue 300).
pub const RECORD_BAND: Rect = Rect::new(0, 580, 1872, 240);
/// Damage region for a partial refresh on [`RECORD_BAND`].
pub const RECORD_BAND_AREA: Area = Area {
    x: 0,
    y: 580,
    w: 1872,
    h: 240,
};

/// Level bar geometry on the result screen (matches the firmware `mic_test` build).
const BAR: Rect = Rect::new(136, 652, 1600, 100);
const BAR_LINE: i32 = 4;
/// Max bar fill width in pixels (outline inset `4 * BAR_LINE` on the bar width).
pub const BAR_FILL_PX: u16 = 1584;
/// Bar is empty at this level and below (dBFS).
const BAR_FLOOR_DB: f64 = -60.0;

/// Boot prompt.
pub const TEXT_PROMPT: &str = "MIC TEST - press RIGHT button (5 s)";
/// Shown as soon as the right button is pressed.
pub const TEXT_RECORDING: &str = "RECORDING 5 s...";
/// Before deep sleep.
pub const TEXT_SLEEPING: &str = "MIC TEST - sleeping";

/// On-panel state of the mic-test build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Idle, waiting for the right button.
    Prompt,
    /// A recording is in progress.
    Recording,
    /// One finished capture with level bar and stats.
    Result {
        /// Recording index (1, 2, 3, …).
        block: u32,
        /// RMS of the capture (no DC).
        rms: u16,
        /// Peak sample magnitude.
        peak: u16,
        /// Samples at full scale.
        clipped: usize,
        /// Bar fill width in pixels inside the outline.
        bar_px: u16,
    },
    /// About to enter deep sleep.
    Sleeping,
}

/// Bar length in pixels for `rms`: linear in dBFS from -60 dB (0 px) to 0 dB (`full_px`).
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn bar_px(rms: u16, full_px: u16) -> u16 {
    if rms == 0 {
        return 0;
    }
    let db = 20.0 * libm::log10(f64::from(rms) / 32768.0);
    let part = ((db - BAR_FLOOR_DB) / -BAR_FLOOR_DB).clamp(0.0, 1.0);
    libm::round(part * f64::from(full_px)) as u16
}

/// Fills the panel white and draws `screen`.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, screen: Screen) {
    let _ = fb.clear(Gray4::WHITE);
    match screen {
        Screen::Prompt => center_line(fb, TEXT_PROMPT),
        Screen::Recording => center_line(fb, TEXT_RECORDING),
        Screen::Result {
            block,
            rms,
            peak,
            clipped,
            bar_px,
        } => draw_result(fb, block, rms, peak, clipped, bar_px),
        Screen::Sleeping => center_line(fb, TEXT_SLEEPING),
    }
}

/// Draws the recording line on an existing frame (partial refresh).
pub fn draw_recording_band<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>) {
    let band = RECORD_BAND;
    let _ = fb.fill_solid(&band.rectangle(), Gray4::WHITE);
    body_line(fb, band.x + band.w / 2, band.y + band.h / 2, TEXT_RECORDING);
}

fn center_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, line: &str) {
    body_line(fb, i32::from(WIDTH) / 2, STATE_Y, line);
}

fn body_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, x: i32, y: i32, line: &str) {
    text::draw_text(
        fb,
        BODY_FONT,
        Point::new(x, y),
        Align::Center,
        Gray4::BLACK,
        line,
    );
}

fn draw_result<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    block: u32,
    rms: u16,
    peak: u16,
    clipped: usize,
    fill_px: u16,
) {
    draw_bar(fb, fill_px);
    let stats_y = BAR.y - 80;
    let col = i32::from(WIDTH) / 2;
    let lines = [
        format!("block {block}"),
        format!("rms {rms}"),
        format!("peak {peak}"),
        format!("clipped {clipped}"),
    ];
    for (i, line) in lines.iter().enumerate() {
        let row = i32::try_from(i).unwrap_or(0);
        let y = stats_y + row * 72;
        text::draw_text(
            fb,
            STAT_FONT,
            Point::new(col, y),
            Align::Center,
            Gray4::BLACK,
            line,
        );
    }
}

fn draw_bar<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, fill_px: u16) {
    let outer = BAR;
    let inner = Rect::new(
        outer.x + BAR_LINE,
        outer.y + BAR_LINE,
        outer.w - 2 * BAR_LINE,
        outer.h - 2 * BAR_LINE,
    );
    for rect in [
        Rect::new(outer.x, outer.y, outer.w, BAR_LINE),
        Rect::new(outer.x, outer.y + outer.h - BAR_LINE, outer.w, BAR_LINE),
        Rect::new(outer.x, outer.y, BAR_LINE, outer.h),
        Rect::new(outer.x + outer.w - BAR_LINE, outer.y, BAR_LINE, outer.h),
    ] {
        let _ = fb.fill_solid(&rect.rectangle(), Gray4::BLACK);
    }
    if fill_px > 0 {
        let fill = Rect::new(inner.x, inner.y, i32::from(fill_px), inner.h);
        let _ = fb.fill_solid(&fill.rectangle(), Gray4::BLACK);
    }
}
