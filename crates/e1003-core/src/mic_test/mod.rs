//! Microphone test build: button pins, the heard / too quiet decision and the plain-language
//! on-panel screens (issues 300 and 308).
//!
//! The firmware draws these screens; the host checks the decisions and golden PNGs in
//! `e1003-sim`. The screens tell the user what to do next and if the test passed; the
//! developer numbers are in one small line at the bottom of the result.

#[cfg(test)]
mod tests;

use alloc::format;
use alloc::string::String;

use crate::framebuffer::{Area, FrameBuffer};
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

/// Recording length in seconds.
pub const RECORD_S: u8 = 5;
/// Default heard limit: the loudest 100 ms window must have at least this RMS. #276 measured
/// about 10 for a quiet room and 100 to 230 for speech.
pub const MIC_HEARD_RMS: u16 = 60;

/// Idle line (large).
pub const TEXT_PRESS: &str = "PRESS RIGHT BUTTON";
/// Idle line under [`TEXT_PRESS`].
pub const TEXT_PRESS_SUB: &str = "to record 5 seconds";
/// Shown while the microphone records.
pub const TEXT_RECORDING: &str = "RECORDING";
/// Next step on the result screen (large).
pub const TEXT_AGAIN: &str = "PRESS RIGHT BUTTON AGAIN";
/// Before deep sleep (large).
pub const TEXT_SLEEPING: &str = "SLEEPING";
/// Line under [`TEXT_SLEEPING`]; the two lines read `SLEEPING - press right button to wake`.
pub const TEXT_SLEEPING_SUB: &str = "press right button to wake";
/// Label at the empty end of the level bar.
pub const TEXT_QUIET_END: &str = "quiet";
/// Label at the full end of the level bar.
pub const TEXT_LOUD_END: &str = "loud";

/// Large lines: DM Sans Bold 60 px at 2x (the atlas has no larger full-text strike).
const BIG_FONT: FontId = FontId::MonthTitle;
const BIG_SCALE: u8 = 2;
/// Second lines and bar labels.
const SUB_FONT: FontId = FontId::MonthTitle;
/// Countdown digits: DM Sans Bold 84 px at 3x.
const COUNT_FONT: FontId = FontId::CardAmountFull;
const COUNT_SCALE: u8 = 3;
/// Developer line.
const DEV_FONT: FontId = FontId::CardSub;

/// Widest line in px (60 px margins).
const MAX_W: u32 = 1752;
const CENTRE_X: i32 = 936;

/// Partial-refresh band of the countdown number.
pub const COUNT_BAND_AREA: Area = Area {
    x: 0,
    y: 560,
    w: 1872,
    h: 440,
};
const COUNT_BAND: Rect = Rect::new(0, 560, 1872, 440);

/// Level bar geometry on the result screen.
const BAR: Rect = Rect::new(236, 400, 1400, 140);
const BAR_LINE: i32 = 6;
/// Max bar fill width in pixels (inside the outline).
pub const BAR_FILL_PX: u16 = 1388;

/// The result of one recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The loudest window reached the heard limit.
    HeardYou,
    /// The loudest window stayed under the heard limit.
    TooQuiet,
}

impl Verdict {
    /// The large result line.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::HeardYou => "HEARD YOU",
            Self::TooQuiet => "TOO QUIET",
        }
    }
}

/// [`Verdict::HeardYou`] when `window_rms` is at least `threshold`.
#[must_use]
pub fn verdict(window_rms: u16, threshold: u16) -> Verdict {
    if window_rms >= threshold {
        Verdict::HeardYou
    } else {
        Verdict::TooQuiet
    }
}

/// The heard limit from the build value `E1003_MIC_HEARD_RMS`; no value or a value that is
/// not a `u16` gives [`MIC_HEARD_RMS`].
#[must_use]
pub fn heard_rms_from_build(raw: Option<&str>) -> u16 {
    raw.and_then(|v| v.trim().parse().ok())
        .unwrap_or(MIC_HEARD_RMS)
}

/// The countdown is on unless the build value `E1003_MIC_COUNTDOWN` is `0`. Turn it off when
/// the partial refreshes make the audio loud or unstable; then only [`TEXT_RECORDING`] shows.
#[must_use]
pub fn countdown_on(raw: Option<&str>) -> bool {
    raw.map(str::trim) != Some("0")
}

/// The countdown numbers in order: 5, 4, 3, 2, 1.
pub fn countdown() -> impl Iterator<Item = u8> {
    (1..=RECORD_S).rev()
}

/// The number to show after `done_s` whole seconds of recording, or `None` when the
/// countdown is off or the recording is done.
#[must_use]
pub fn countdown_at(on: bool, done_s: usize) -> Option<u8> {
    let done = u8::try_from(done_s).ok()?;
    RECORD_S.checked_sub(done).filter(|&left| on && left > 0)
}

/// The text of one countdown number.
#[must_use]
pub fn count_text(left: u8) -> String {
    format!("{left}")
}

/// The record count line on the result screen.
#[must_use]
pub fn done_text(recording: u32) -> String {
    format!("Recording {recording} done")
}

/// Bar fill in pixels for `rms` on a log scale: empty at `threshold / 10`, the middle at
/// `threshold`, full at `threshold * 10`. A zero threshold counts as 1.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the part is clamped to 0..=1, so the result is 0..=full_px"
)]
pub fn level_px(rms: u16, threshold: u16, full_px: u16) -> u16 {
    if rms == 0 {
        return 0;
    }
    let ratio = f64::from(rms) / f64::from(threshold.max(1));
    let part = f64::midpoint(libm::log10(ratio), 1.0).clamp(0.0, 1.0);
    libm::round(part * f64::from(full_px)) as u16
}

/// One finished capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capture {
    /// Recording index (1, 2, 3, …).
    pub recording: u32,
    /// RMS of the loudest 100 ms window (no DC).
    pub window_rms: u16,
    /// RMS of the whole capture (no DC).
    pub rms: u16,
    /// Peak sample magnitude.
    pub peak: u16,
    /// Samples at full scale.
    pub clipped: usize,
    /// Heard limit for [`Capture::window_rms`].
    pub threshold: u16,
}

impl Capture {
    /// The result of this capture.
    #[must_use]
    pub fn verdict(&self) -> Verdict {
        verdict(self.window_rms, self.threshold)
    }
}

/// The small developer line at the bottom of the result screen.
#[must_use]
pub fn dev_line(c: &Capture) -> String {
    format!(
        "rec {} · window rms {} · rms {} · peak {} · clipped {} · limit {}",
        c.recording, c.window_rms, c.rms, c.peak, c.clipped, c.threshold
    )
}

/// On-panel state of the mic-test build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Idle, waiting for the right button.
    Prompt,
    /// A recording is in progress; `left` is the countdown number (`None`: no countdown).
    Recording {
        /// Seconds left.
        left: Option<u8>,
    },
    /// The result of one capture and the next step.
    Result(Capture),
    /// About to enter deep sleep.
    Sleeping,
}

/// Fills the panel white and draws `screen`.
pub fn draw<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, screen: Screen) {
    let _ = fb.clear(Gray4::WHITE);
    match screen {
        Screen::Prompt => {
            big_line(fb, 680, TEXT_PRESS);
            sub_line(fb, 820, TEXT_PRESS_SUB);
        }
        Screen::Recording { left: None } => big_line(fb, 744, TEXT_RECORDING),
        Screen::Recording { left: Some(left) } => {
            big_line(fb, 460, TEXT_RECORDING);
            draw_countdown(fb, left);
        }
        Screen::Result(capture) => draw_result(fb, &capture),
        Screen::Sleeping => {
            big_line(fb, 680, TEXT_SLEEPING);
            sub_line(fb, 820, TEXT_SLEEPING_SUB);
        }
    }
}

/// Redraws only the countdown number in [`COUNT_BAND_AREA`] (partial refresh).
pub fn draw_countdown<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, left: u8) {
    let band = COUNT_BAND;
    let _ = fb.fill_solid(&band.rectangle(), Gray4::WHITE);
    let centre_y = band.y + band.h / 2;
    let baseline = centre_y + i32::from(text::px(COUNT_FONT)) * i32::from(COUNT_SCALE) * 7 / 20;
    text::draw_text_scaled(
        fb,
        COUNT_FONT,
        Point::new(CENTRE_X, baseline),
        Align::Center,
        COUNT_SCALE,
        &count_text(left),
    );
}

fn big_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, y: i32, line: &str) {
    let scale = text::fit_scale(BIG_FONT, line, MAX_W, BIG_SCALE);
    text::draw_text_scaled(
        fb,
        BIG_FONT,
        Point::new(CENTRE_X, y),
        Align::Center,
        scale,
        line,
    );
}

fn sub_line<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, y: i32, line: &str) {
    line_at(fb, SUB_FONT, Point::new(CENTRE_X, y), Align::Center, line);
}

fn line_at<B: AsRef<[u8]> + AsMut<[u8]>>(
    fb: &mut FrameBuffer<B>,
    font: FontId,
    pos: Point,
    align: Align,
    line: &str,
) {
    text::draw_text(fb, font, pos, align, Gray4::BLACK, line);
}

fn draw_result<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, c: &Capture) {
    big_line(fb, 300, c.verdict().text());
    draw_bar(fb, level_px(c.window_rms, c.threshold, BAR_FILL_PX));
    let labels_y = BAR.y + BAR.h + 80;
    line_at(
        fb,
        SUB_FONT,
        Point::new(BAR.x, labels_y),
        Align::Left,
        TEXT_QUIET_END,
    );
    let right = Point::new(BAR.x + BAR.w, labels_y);
    line_at(fb, SUB_FONT, right, Align::Right, TEXT_LOUD_END);
    big_line(fb, 920, TEXT_AGAIN);
    sub_line(fb, 1060, &done_text(c.recording));
    let dev = Point::new(CENTRE_X, 1350);
    line_at(fb, DEV_FONT, dev, Align::Center, &dev_line(c));
}

fn draw_bar<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, fill_px: u16) {
    let outer = BAR;
    let line = BAR_LINE;
    for rect in [
        Rect::new(outer.x, outer.y, outer.w, line),
        Rect::new(outer.x, outer.y + outer.h - line, outer.w, line),
        Rect::new(outer.x, outer.y, line, outer.h),
        Rect::new(outer.x + outer.w - line, outer.y, line, outer.h),
    ] {
        let _ = fb.fill_solid(&rect.rectangle(), Gray4::BLACK);
    }
    let fill = Rect::new(
        outer.x + line,
        outer.y + line,
        i32::from(fill_px),
        outer.h - 2 * line,
    );
    let _ = fb.fill_solid(&fill.rectangle(), Gray4::BLACK);
}
