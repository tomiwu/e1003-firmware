//! Touch and button input (issue 023). Pure code: the firmware reads the GT911 and the GPIO pins
//! and gives raw events here.
//!
//! - [`Mirror`] maps a raw GT911 point to panel pixels (axis order and flips come from HW 029).
//! - [`TouchFlow`] turns raw points into taps: one tap per press, a debounce time between taps,
//!   and one tap kept while the panel refreshes. The kept tap is used after the refresh only when
//!   it is younger than [`QUEUE_MAX_AGE_MS`].
//! - [`route`] maps a tap to a target: month grid, a status-bar view chip or info slot.
//! - [`Highlight`] keeps the pressed target inverted for [`INVERT_MS`].
//! - [`button_action`] maps the hardware buttons.
//! - [`RefreshHold`] turns a Refresh press into [`ButtonAction::Refresh`] or
//!   [`ButtonAction::ForceOta`] (issue 139).

#[cfg(test)]
mod tests;

use crate::framebuffer::{HEIGHT, WIDTH};
use crate::layout::Rect;
use crate::month_grid::{GridTarget, MonthGridView};

/// Shortest time between two taps, in ms. A shorter gap is contact bounce.
pub const DEBOUNCE_MS: u32 = 150;
/// Oldest kept tap that is still used after a refresh, in ms.
pub const QUEUE_MAX_AGE_MS: u32 = 1500;
/// Time the pressed target stays inverted, in ms.
pub const INVERT_MS: u32 = 3000;

/// Time the finger must stay on the "paid" button, in ms (UI spec v6.0, section 6.6).
pub const HOLD_MS: u32 = 1000;

/// Time the Refresh button must stay down for a forced OTA check, in ms (issue 139).
pub const FORCE_OTA_MS: u32 = 3000;

/// Quote view chip (#191). Same value as [`crate::layout::QUOTE_CHIP`].
const QUOTE_AREA: Rect = crate::layout::QUOTE_CHIP;
/// Weather view chip (UI spec v6.0 section 3.1). Same value as [`crate::layout::WEATHER_BUTTON`].
const WEATHER_AREA: Rect = crate::layout::WEATHER_BUTTON;
/// Meteogram view chip (#194). Same value as [`crate::layout::METEOGRAM_CHIP`].
const METEOGRAM_AREA: Rect = crate::layout::METEOGRAM_CHIP;

/// A point in panel pixels (landscape, origin top left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    /// Column.
    pub x: i32,
    /// Row.
    pub y: i32,
}

/// Axis order and flips from the GT911 frame to the panel frame. HW 029 gives the values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mirror {
    /// Swap x and y first.
    pub swap_xy: bool,
    /// Then mirror x (`WIDTH - 1 - x`).
    pub flip_x: bool,
    /// Then mirror y (`HEIGHT - 1 - y`).
    pub flip_y: bool,
}

impl Mirror {
    /// Maps a raw point. `None` when the result is off the panel.
    #[must_use]
    pub fn map(self, raw_x: u16, raw_y: u16) -> Option<Point> {
        let (x, y) = if self.swap_xy {
            (raw_y, raw_x)
        } else {
            (raw_x, raw_y)
        };
        if x >= WIDTH || y >= HEIGHT {
            return None;
        }
        let x = if self.flip_x { WIDTH - 1 - x } else { x };
        let y = if self.flip_y { HEIGHT - 1 - y } else { y };
        Some(Point {
            x: i32::from(x),
            y: i32::from(y),
        })
    }
}

/// A tap at a panel point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tap {
    /// Where.
    pub at: Point,
    /// When the finger went down, in ms since boot.
    pub t_ms: u32,
}

/// Touch state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TouchFlow {
    pressed: bool,
    last_tap: Option<u32>,
    busy: bool,
    queued: Option<Tap>,
}

impl TouchFlow {
    /// One touch read. `point` is `None` when no finger is on the panel. Returns a tap to handle
    /// now: on the first read of a new press, not in the debounce time, and not during a refresh.
    pub fn read(&mut self, point: Option<Point>, t_ms: u32) -> Option<Tap> {
        let Some(at) = point else {
            self.pressed = false;
            return None;
        };
        if self.pressed {
            return None;
        }
        self.pressed = true;
        if self
            .last_tap
            .is_some_and(|last| t_ms.wrapping_sub(last) < DEBOUNCE_MS)
        {
            return None;
        }
        self.last_tap = Some(t_ms);
        let tap = Tap { at, t_ms };
        if self.busy {
            // Keep only the first tap of a refresh.
            self.queued.get_or_insert(tap);
            return None;
        }
        Some(tap)
    }

    /// The panel starts a refresh. Taps are kept, not handled.
    pub fn refresh_started(&mut self) {
        self.busy = true;
    }

    /// The refresh is done. Returns the kept tap when it is younger than [`QUEUE_MAX_AGE_MS`].
    pub fn refresh_done(&mut self, t_ms: u32) -> Option<Tap> {
        self.busy = false;
        self.queued
            .take()
            .filter(|tap| t_ms.wrapping_sub(tap.t_ms) < QUEUE_MAX_AGE_MS)
    }

    /// True while a refresh runs.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.busy
    }
}

/// What a tap hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Month grid: month buttons, a day, or "today".
    Grid(GridTarget),
    /// Quote view chip in the top bar.
    Quote,
    /// Weather view chip in the top bar (opens the clothes view).
    Weather,
    /// Meteogram view chip in the top bar.
    Meteogram,
    /// Info slot; the slot module finds the fine target.
    Slot(Point),
}

/// The screen state that the hit test needs.
#[derive(Debug, Clone, Copy)]
pub struct RouteInput {
    /// The month grid view.
    pub grid: MonthGridView,
    /// The lower widget (includes the 4 px line).
    pub slot: Rect,
}

/// Maps a tap to a target. A tap on nothing, or on a hidden button, gives `None`.
#[must_use]
pub fn route(input: &RouteInput, at: Point) -> Option<Target> {
    if let Some(t) = input.grid.hit(at.x, at.y) {
        return Some(Target::Grid(t));
    }
    if QUOTE_AREA.contains(at.x, at.y) {
        return Some(Target::Quote);
    }
    if WEATHER_AREA.contains(at.x, at.y) {
        return Some(Target::Weather);
    }
    if METEOGRAM_AREA.contains(at.x, at.y) {
        return Some(Target::Meteogram);
    }
    input.slot.contains(at.x, at.y).then_some(Target::Slot(at))
}

/// Keeps one target inverted for [`INVERT_MS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Highlight {
    shown: Option<(Rect, u32)>,
}

impl Highlight {
    /// Inverts `rect` from `t_ms`. Returns the rectangle to restore first, if another one is
    /// still inverted.
    pub fn press(&mut self, rect: Rect, t_ms: u32) -> Option<Rect> {
        self.shown
            .replace((rect, t_ms))
            .map(|(old, _)| old)
            .filter(|old| *old != rect)
    }

    /// Returns the rectangle to restore when its time is over.
    pub fn tick(&mut self, t_ms: u32) -> Option<Rect> {
        let (rect, since) = self.shown?;
        (t_ms.wrapping_sub(since) >= INVERT_MS).then(|| {
            self.shown = None;
            rect
        })
    }
}

/// The hardware buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    /// GPIO3.
    Refresh,
    /// GPIO4 (also the deep sleep wake pin).
    Home,
    /// GPIO5. Its use waits for HW 029.
    Third,
}

/// What a button press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    /// Short press of Refresh: fetch the data now.
    Refresh,
    /// Long press of Refresh: forced OTA check (issue 139).
    ForceOta,
    /// Show today (main view), then fetch.
    TodayAndFetch,
}

/// The action of a button. GPIO5 has none yet. Refresh short/long comes from
/// [`RefreshHold`], not this map.
#[must_use]
pub fn button_action(button: Button) -> Option<ButtonAction> {
    match button {
        Button::Refresh => Some(ButtonAction::Refresh),
        Button::Home => Some(ButtonAction::TodayAndFetch),
        Button::Third => None,
    }
}

/// Edge detector with debounce for one active-low button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonEdge {
    down: bool,
    last_press: Option<u32>,
}

impl ButtonEdge {
    /// One pin read (`low` = pressed). True on a new press after the debounce time.
    pub fn read(&mut self, low: bool, t_ms: u32) -> bool {
        let was_down = core::mem::replace(&mut self.down, low);
        if !low || was_down {
            return false;
        }
        if self
            .last_press
            .is_some_and(|last| t_ms.wrapping_sub(last) < DEBOUNCE_MS)
        {
            return false;
        }
        self.last_press = Some(t_ms);
        true
    }
}

/// Refresh button: short release → [`ButtonAction::Refresh`], hold ≥ [`FORCE_OTA_MS`] →
/// [`ButtonAction::ForceOta`].
///
/// `since` is `Some` while the pin is held (press start time). `last_down` is the last press
/// start, used for debounce after release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RefreshHold {
    since: Option<u32>,
    last_down: Option<u32>,
    long_sent: bool,
}

impl RefreshHold {
    /// One pin read (`low` = pressed). See the type docs for the return value.
    pub fn read(&mut self, low: bool, t_ms: u32) -> Option<ButtonAction> {
        if low {
            self.while_down(t_ms)
        } else {
            self.on_release()
        }
    }

    fn while_down(&mut self, t_ms: u32) -> Option<ButtonAction> {
        let Some(since) = self.since else {
            return self.begin_press(t_ms);
        };
        if self.long_sent || t_ms.wrapping_sub(since) < FORCE_OTA_MS {
            return None;
        }
        self.long_sent = true;
        Some(ButtonAction::ForceOta)
    }

    fn begin_press(&mut self, t_ms: u32) -> Option<ButtonAction> {
        if self
            .last_down
            .is_some_and(|last| t_ms.wrapping_sub(last) < DEBOUNCE_MS)
        {
            return None;
        }
        self.since = Some(t_ms);
        self.last_down = Some(t_ms);
        self.long_sent = false;
        None
    }

    fn on_release(&mut self) -> Option<ButtonAction> {
        self.since.take()?;
        if self.long_sent {
            self.long_sent = false;
            None
        } else {
            Some(ButtonAction::Refresh)
        }
    }
}

/// One step of the "paid" hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldStep {
    /// The finger stays. The value is the progress in percent (0 to 99).
    Waiting(u8),
    /// The finger stayed for [`HOLD_MS`].
    Done,
    /// The finger left too early.
    Released,
}

/// The "paid" hold: the finger must stay for [`HOLD_MS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hold {
    since: u32,
}

impl Hold {
    /// The finger went down at `t_ms`.
    #[must_use]
    pub fn start(t_ms: u32) -> Self {
        Self { since: t_ms }
    }

    /// The state at `t_ms`. `down` is true while a finger is on the panel.
    #[must_use]
    pub fn step(self, down: bool, t_ms: u32) -> HoldStep {
        let elapsed = t_ms.wrapping_sub(self.since);
        if !down {
            HoldStep::Released
        } else if elapsed >= HOLD_MS {
            HoldStep::Done
        } else {
            HoldStep::Waiting(u8::try_from(elapsed * 100 / HOLD_MS).unwrap_or(99))
        }
    }
}
