//! The state machine of one ask (PRD voice-ask sections 5, 7 and 8, VA-F10, VA-F11, VA-D15,
//! VA-D16, VA-D20; ADR 0010). Pure code: the inputs and the time come in as values.
//!
//! [`Session::handle`] gives the refresh step of each transition, or `None` when the state does
//! not change. While the session is not [`State::Closed`], the firmware gives every press and
//! touch to the session and starts no other action for it (VA-F10).

#[cfg(test)]
mod tests;

use crate::ask::contract::ErrorScreen;
use crate::ask::stop_rule::StopReason;
use crate::framebuffer::{Area, HEIGHT, WIDTH};
use crate::refresh_policy::{RefreshMode, Step};

/// No `transcript` event this long after the recording stop: server error (VA-T7).
pub const TRANSCRIPT_TIMEOUT_MS: u64 = 10_000;
/// No `answer` event this long after the recording stop: server error (VA-T7b).
pub const ANSWER_TIMEOUT_MS: u64 = 20_000;
/// The answer closes after this time (VA-T8).
pub const ANSWER_SHOWN_MS: u64 = 180_000;
/// The error card closes after this time (VA-T9).
pub const ERROR_SHOWN_MS: u64 = 5000;

const CARD_W: u16 = 800;
const CARD_H: u16 = 900;

/// The state card area: 800 x 900 px, centred on the panel (PRD section 6).
pub const CARD: Area = Area {
    x: (WIDTH - CARD_W) / 2,
    y: (HEIGHT - CARD_H) / 2,
    w: CARD_W,
    h: CARD_H,
};

/// The question header strip at the top of the panel (PRD section 7a: 1872 x 210 px).
pub const HEADER_STRIP: Area = Area {
    x: 0,
    y: 0,
    w: WIDTH,
    h: 210,
};

/// The card that the recording shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The "listening, wait" card: no speech yet.
    Wait,
    /// The "speech" card: the VAD found speech.
    Speech,
}

/// The state of one ask. The times are in ms of the clock that the firmware gives to
/// [`Session::handle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The microphone records.
    Recording(Phase),
    /// The hourglass card. `stop_ms` is the recording stop.
    Thinking { stop_ms: u64 },
    /// The hourglass card and the question header strip.
    ThinkingWithQuestion { stop_ms: u64 },
    /// The answer screen, shown at `shown_ms`.
    Answer { shown_ms: u64 },
    /// The "no speech" or "server error" card, shown at `shown_ms`.
    ErrorCard { screen: ErrorScreen, shown_ms: u64 },
    /// The ask is done. The calendar is on the panel.
    Closed,
}

/// One input to the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// The stop rule stopped the recording (the fields of [`crate::ask::stop_rule::Decision`]).
    Stopped {
        reason: StopReason,
        speech_end_ms: Option<u32>,
    },
    /// The VAD found the start of speech.
    SpeechStart,
    /// The `transcript` event arrived.
    Transcript,
    /// The `answer` event arrived.
    Answer,
    /// The ask failed (an `error` event, a parse error, or a Wi-Fi or HTTP failure).
    Error(ErrorScreen),
    /// A press of the right button. During the recording the stop rule gets it (VA-T5).
    RightPress,
    /// A press of another button.
    OtherPress,
    /// A touch.
    Touch,
    /// Time passed; the timers use the time of this call.
    Tick,
}

/// One ask, from the button press to the close.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Session {
    state: State,
}

type Next = Option<(State, Step)>;

impl Session {
    /// A new ask in the "listening, wait" state, and the step that draws the wait card.
    #[must_use]
    pub fn start() -> (Self, Step) {
        let state = State::Recording(Phase::Wait);
        (Self { state }, card(RefreshMode::Gc16))
    }

    /// The state now.
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// Gives `input` at the time `now_ms`. Returns the refresh step of the transition, or
    /// `None` when the state does not change. A timer that ended at `now_ms` comes before
    /// the input, so a late event does not change the result of the timer.
    pub fn handle(&mut self, input: Input, now_ms: u64) -> Option<Step> {
        let (state, step) =
            timed_out(self.state, now_ms).or_else(|| on_input(self.state, input, now_ms))?;
        self.state = state;
        Some(step)
    }
}

fn card(mode: RefreshMode) -> Step {
    Step { area: CARD, mode }
}

fn error(screen: ErrorScreen, now_ms: u64) -> (State, Step) {
    let state = State::ErrorCard {
        screen,
        shown_ms: now_ms,
    };
    (state, card(RefreshMode::Gc16))
}

fn full_gc16() -> Step {
    Step {
        area: Area::FULL,
        mode: RefreshMode::Gc16,
    }
}

fn close() -> (State, Step) {
    (State::Closed, full_gc16())
}

/// The start and the length of the timer of `state` (VA-T7, VA-T7b, VA-T8, VA-T9).
fn timer(state: State) -> Option<(u64, u64)> {
    match state {
        State::Thinking { stop_ms } => Some((stop_ms, TRANSCRIPT_TIMEOUT_MS)),
        State::ThinkingWithQuestion { stop_ms } => Some((stop_ms, ANSWER_TIMEOUT_MS)),
        State::Answer { shown_ms } => Some((shown_ms, ANSWER_SHOWN_MS)),
        State::ErrorCard { shown_ms, .. } => Some((shown_ms, ERROR_SHOWN_MS)),
        State::Recording(_) | State::Closed => None,
    }
}

/// The thinking timers give the "server error" card; the other timers close. A clock before
/// the start of the timer counts as no time.
fn timed_out(state: State, now_ms: u64) -> Next {
    let (since_ms, ms) = timer(state)?;
    if now_ms.saturating_sub(since_ms) < ms {
        return None;
    }
    match state {
        State::Thinking { .. } | State::ThinkingWithQuestion { .. } => {
            Some(error(ErrorScreen::ServerError, now_ms))
        }
        _ => Some(close()),
    }
}

/// The inputs before a timer ends. Inputs on the error card have no effect.
fn on_input(state: State, input: Input, now_ms: u64) -> Next {
    match state {
        State::Recording(phase) => recording(phase, input, now_ms),
        State::Thinking { stop_ms } => thinking(stop_ms, input, now_ms),
        State::ThinkingWithQuestion { .. } => waiting(input, now_ms),
        State::Answer { .. } => answer(input),
        State::ErrorCard { .. } | State::Closed => None,
    }
}

/// The speech card shows one time (one DU). A stop without speech (also a press before speech)
/// gives the "no speech" card and no upload (VA-T6).
fn recording(phase: Phase, input: Input, now_ms: u64) -> Next {
    match input {
        Input::SpeechStart if phase == Phase::Wait => {
            Some((State::Recording(Phase::Speech), card(RefreshMode::Du)))
        }
        Input::Stopped {
            reason,
            speech_end_ms,
        } => Some(stopped(reason, speech_end_ms, now_ms)),
        Input::Error(screen) => Some(error(screen, now_ms)),
        _ => None,
    }
}

fn stopped(reason: StopReason, speech_end_ms: Option<u32>, now_ms: u64) -> (State, Step) {
    if reason == StopReason::NoSpeech || speech_end_ms.is_none() {
        return error(ErrorScreen::NoSpeech, now_ms);
    }
    (State::Thinking { stop_ms: now_ms }, card(RefreshMode::Gc16))
}

/// Before the transcript: the transcript gives the one header-strip DU (VA-D20). After it, a
/// second transcript changes nothing.
fn thinking(stop_ms: u64, input: Input, now_ms: u64) -> Next {
    if input != Input::Transcript {
        return waiting(input, now_ms);
    }
    let step = Step {
        area: HEADER_STRIP,
        mode: RefreshMode::Du,
    };
    Some((State::ThinkingWithQuestion { stop_ms }, step))
}

/// Both thinking states: the right button cancels; touch and other buttons have no effect
/// (VA-F11, VA-D15).
fn waiting(input: Input, now_ms: u64) -> Next {
    match input {
        Input::Answer => Some((State::Answer { shown_ms: now_ms }, full_gc16())),
        Input::Error(screen) => Some(error(screen, now_ms)),
        Input::RightPress => Some(close()),
        _ => None,
    }
}

/// Any press or touch closes the answer (VA-F10).
fn answer(input: Input) -> Next {
    matches!(input, Input::RightPress | Input::OtherPress | Input::Touch).then(close)
}
