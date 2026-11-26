#[cfg(test)]
mod tests;

use crate::framebuffer::{HEIGHT, WIDTH};
use crate::layout::Rect;
use crate::month_grid::{GridTarget, MonthGridView};

pub const DEBOUNCE_MS: u32 = 150;
pub const QUEUE_MAX_AGE_MS: u32 = 1500;
pub const INVERT_MS: u32 = 3000;

pub const HOLD_MS: u32 = 1000;

pub const FORCE_OTA_MS: u32 = 3000;

const QUOTE_AREA: Rect = crate::layout::QUOTE_CHIP;
const WEATHER_AREA: Rect = crate::layout::WEATHER_BUTTON;
const METEOGRAM_AREA: Rect = crate::layout::METEOGRAM_CHIP;

/// A point in panel pixels (landscape, origin top left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Axis order and flips from the GT911 frame to the panel frame. HW 029 gives the values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mirror {
    pub swap_xy: bool,
    pub flip_x: bool,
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
    pub at: Point,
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
    Grid(GridTarget),
    Quote,
    Weather,
    Meteogram,
    Slot(Point),
}

/// The screen state that the hit test needs.
#[derive(Debug, Clone, Copy)]
pub struct RouteInput {
    pub grid: MonthGridView,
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

    /// Clears the inverted target at once (issue 335): a tap draws it normal in its final
    /// frame. Returns the rectangle to draw again.
    pub fn take(&mut self) -> Option<Rect> {
        self.shown.take().map(|(rect, _)| rect)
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
    Refresh,
    Home,
    Third,
}

/// What a button press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    Refresh,
    ForceOta,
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
    Waiting(u8),
    Done,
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
