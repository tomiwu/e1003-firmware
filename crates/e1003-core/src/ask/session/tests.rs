use super::*;
use alloc::vec::Vec;

const T0: u64 = 50_000;

/// A fake clock: the time is a value that the test moves.
struct FakeClock(u64);

impl FakeClock {
    fn advance(&mut self, ms: u64) -> u64 {
        self.0 += ms;
        self.0
    }
}

const CARD_GC16: Option<Step> = Some(Step {
    area: CARD,
    mode: RefreshMode::Gc16,
});
const CARD_DU: Option<Step> = Some(Step {
    area: CARD,
    mode: RefreshMode::Du,
});
const STRIP_DU: Option<Step> = Some(Step {
    area: HEADER_STRIP,
    mode: RefreshMode::Du,
});
const FULL_GC16: Option<Step> = Some(Step {
    area: Area::FULL,
    mode: RefreshMode::Gc16,
});

const WAIT: State = State::Recording(Phase::Wait);
const SPEECH: State = State::Recording(Phase::Speech);
const THINKING: State = State::Thinking { stop_ms: T0 };
const QUESTION: State = State::ThinkingWithQuestion { stop_ms: T0 };
const ANSWER: State = State::Answer { shown_ms: T0 };
const NO_SPEECH: State = State::ErrorCard {
    screen: ErrorScreen::NoSpeech,
    shown_ms: T0,
};
const SERVER: State = State::ErrorCard {
    screen: ErrorScreen::ServerError,
    shown_ms: T0,
};

const STATES: [State; 8] = [
    WAIT,
    SPEECH,
    THINKING,
    QUESTION,
    ANSWER,
    NO_SPEECH,
    SERVER,
    State::Closed,
];

const HEARD: Input = Input::Stopped {
    reason: StopReason::Silence,
    speech_end_ms: Some(4000),
};
const MAX_HEARD: Input = Input::Stopped {
    reason: StopReason::MaxLength,
    speech_end_ms: Some(59_000),
};
const PRESS_HEARD: Input = Input::Stopped {
    reason: StopReason::Press,
    speech_end_ms: Some(3000),
};
const NOT_HEARD: Input = Input::Stopped {
    reason: StopReason::NoSpeech,
    speech_end_ms: None,
};
const PRESS_NOT_HEARD: Input = Input::Stopped {
    reason: StopReason::Press,
    speech_end_ms: None,
};
const ERR_NO_SPEECH: Input = Input::Error(ErrorScreen::NoSpeech);
const ERR_SERVER: Input = Input::Error(ErrorScreen::ServerError);

const INPUTS: [Input; 13] = [
    HEARD,
    MAX_HEARD,
    PRESS_HEARD,
    NOT_HEARD,
    PRESS_NOT_HEARD,
    Input::SpeechStart,
    Input::Transcript,
    Input::Answer,
    ERR_NO_SPEECH,
    ERR_SERVER,
    Input::RightPress,
    Input::OtherPress,
    Input::Touch,
];

fn at(t: u64, screen: ErrorScreen) -> State {
    State::ErrorCard {
        screen,
        shown_ms: t,
    }
}

/// Every transition that changes the state: (state, input, time, next state, refresh step).
/// The input arrives 1 s after `T0`, before any timer ends.
fn transitions() -> Vec<(State, Input, State, Option<Step>)> {
    let now = T0 + 1000;
    let mut rows = alloc::vec![
        (WAIT, Input::SpeechStart, SPEECH, CARD_DU),
        (THINKING, Input::Transcript, QUESTION, STRIP_DU),
        (ANSWER, Input::RightPress, State::Closed, FULL_GC16),
        (ANSWER, Input::OtherPress, State::Closed, FULL_GC16),
        (ANSWER, Input::Touch, State::Closed, FULL_GC16),
    ];
    for rec in [WAIT, SPEECH] {
        for heard in [HEARD, MAX_HEARD, PRESS_HEARD] {
            rows.push((rec, heard, State::Thinking { stop_ms: now }, CARD_GC16));
        }
        for quiet in [NOT_HEARD, PRESS_NOT_HEARD] {
            rows.push((rec, quiet, at(now, ErrorScreen::NoSpeech), CARD_GC16));
        }
    }
    for open in [WAIT, SPEECH, THINKING, QUESTION] {
        rows.push((
            open,
            ERR_NO_SPEECH,
            at(now, ErrorScreen::NoSpeech),
            CARD_GC16,
        ));
        rows.push((
            open,
            ERR_SERVER,
            at(now, ErrorScreen::ServerError),
            CARD_GC16,
        ));
    }
    for thinking in [THINKING, QUESTION] {
        rows.push((
            thinking,
            Input::Answer,
            State::Answer { shown_ms: now },
            FULL_GC16,
        ));
        rows.push((thinking, Input::RightPress, State::Closed, FULL_GC16));
    }
    rows
}

#[test]
fn every_state_and_input_follows_the_table() {
    let table = transitions();
    for state in STATES {
        for input in INPUTS {
            let mut s = Session { state };
            let step = s.handle(input, T0 + 1000);
            let row = table.iter().find(|r| r.0 == state && r.1 == input);
            let (next, want) = row.map_or((state, None), |r| (r.2, r.3));
            assert_eq!((s.state(), step), (next, want), "{state:?} + {input:?}");
        }
    }
}

#[test]
fn start_shows_the_wait_card() {
    let (s, step) = Session::start();
    assert_eq!((s.state(), Some(step)), (WAIT, CARD_GC16));
}

/// For each timer: the tick 1 ms before the end changes nothing; the tick at the end does.
#[test]
fn timers_end_at_their_time() {
    let cases = [
        (
            THINKING,
            10_000,
            at(T0 + 10_000, ErrorScreen::ServerError),
            CARD_GC16,
        ),
        (
            QUESTION,
            20_000,
            at(T0 + 20_000, ErrorScreen::ServerError),
            CARD_GC16,
        ),
        (ANSWER, 180_000, State::Closed, FULL_GC16),
        (NO_SPEECH, 5000, State::Closed, FULL_GC16),
        (SERVER, 5000, State::Closed, FULL_GC16),
    ];
    for (state, ms, next, want) in cases {
        let mut clock = FakeClock(T0);
        let mut s = Session { state };
        assert_eq!(
            s.handle(Input::Tick, clock.advance(ms - 1)),
            None,
            "{state:?}"
        );
        assert_eq!(s.state(), state);
        assert_eq!(s.handle(Input::Tick, clock.advance(1)), want, "{state:?}");
        assert_eq!(s.state(), next);
    }
}

#[test]
fn ticks_do_nothing_in_recording_and_closed() {
    for state in [WAIT, SPEECH, State::Closed] {
        let mut s = Session { state };
        assert_eq!(s.handle(Input::Tick, u64::MAX), None);
        assert_eq!(s.state(), state);
    }
}

#[test]
fn a_clock_before_the_start_of_a_timer_counts_as_no_time() {
    let mut s = Session { state: THINKING };
    assert_eq!(s.handle(Input::Tick, 0), None);
    assert_eq!(s.state(), THINKING);
}

/// An event that arrives after the end of a timer, with no tick before it, gives the result of
/// the timer.
#[test]
fn a_late_event_gives_the_result_of_the_timer() {
    let server = |ms| at(T0 + ms, ErrorScreen::ServerError);
    let cases = [
        (
            THINKING,
            Input::Transcript,
            10_000,
            server(10_000),
            CARD_GC16,
        ),
        (THINKING, Input::Answer, 10_000, server(10_000), CARD_GC16),
        (QUESTION, Input::Answer, 20_000, server(20_000), CARD_GC16),
        (
            QUESTION,
            Input::RightPress,
            20_000,
            server(20_000),
            CARD_GC16,
        ),
        (ANSWER, Input::Transcript, 180_000, State::Closed, FULL_GC16),
        (NO_SPEECH, Input::Touch, 5000, State::Closed, FULL_GC16),
    ];
    for (state, input, ms, next, want) in cases {
        let mut s = Session { state };
        assert_eq!(s.handle(input, T0 + ms), want, "{state:?} + {input:?}");
        assert_eq!(s.state(), next, "{state:?} + {input:?}");
    }
}

#[test]
fn the_answer_timer_counts_from_the_stop_not_from_the_transcript() {
    let mut clock = FakeClock(T0);
    let mut s = Session { state: THINKING };
    assert_eq!(s.handle(Input::Transcript, clock.advance(9000)), STRIP_DU);
    assert_eq!(s.handle(Input::Tick, clock.advance(10_999)), None);
    assert_eq!(s.handle(Input::Tick, clock.advance(1)), CARD_GC16);
    assert_eq!(s.state(), at(T0 + 20_000, ErrorScreen::ServerError));
}

/// One full ask: exactly one header-strip DU for the transcript, one full GC16 for the answer,
/// one DU for the speech card, and one full GC16 at the close.
#[test]
fn a_full_ask_gives_the_refresh_plan_of_the_prd() {
    let mut clock = FakeClock(T0);
    let (mut s, first) = Session::start();
    let inputs = [
        (Input::SpeechStart, 800),
        (Input::SpeechStart, 16),
        (Input::Touch, 100),
        (HEARD, 3000),
        (Input::Tick, 500),
        (Input::Transcript, 700),
        (Input::Transcript, 10),
        (Input::OtherPress, 100),
        (Input::Tick, 1000),
        (Input::Answer, 3000),
        (Input::Tick, 60_000),
        (Input::Touch, 1000),
        (Input::RightPress, 100),
    ];
    let mut steps = alloc::vec![Some(first)];
    steps.extend(inputs.iter().map(|&(i, ms)| s.handle(i, clock.advance(ms))));
    let steps: Vec<Step> = steps.into_iter().flatten().collect();
    let want = [
        CARD_GC16, CARD_DU, CARD_GC16, STRIP_DU, FULL_GC16, FULL_GC16,
    ];
    assert_eq!(steps, want.into_iter().flatten().collect::<Vec<_>>());
    assert_eq!(s.state(), State::Closed);
}

#[test]
fn the_card_is_centred_and_the_strip_is_above_it() {
    assert_eq!(
        CARD,
        Area {
            x: 536,
            y: 252,
            w: 800,
            h: 900
        }
    );
    assert_eq!(
        HEADER_STRIP,
        Area {
            x: 0,
            y: 0,
            w: 1872,
            h: 210
        }
    );
    const { assert!(HEADER_STRIP.h <= CARD.y) };
}
