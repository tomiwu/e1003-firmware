use super::*;
use alloc::vec::Vec;
use proptest::prelude::*;

const FRAME_MS: u32 = 16;
const SETTINGS: [u32; 3] = [1000, 600, 2000];

/// A script of one recording on the 16 ms frame grid, to 70 s.
struct Script {
    /// Speech in `[start, end)`, in ms.
    speech: Vec<(u32, u32)>,
    /// Time of the press, in ms.
    press: Option<u32>,
}

impl Script {
    fn quiet() -> Self {
        Self {
            speech: Vec::new(),
            press: None,
        }
    }

    fn speech(mut self, start: u32, end: u32) -> Self {
        self.speech.push((start, end));
        self
    }

    fn press(mut self, t: u32) -> Self {
        self.press = Some(t);
        self
    }

    fn frames(&self) -> impl Iterator<Item = Frame> + '_ {
        (0..=70_000 / FRAME_MS).map(|k| {
            let t_ms = k * FRAME_MS;
            Frame {
                t_ms,
                speech: self.speech.iter().any(|&(s, e)| (s..e).contains(&t_ms)),
                press: self.press == Some(t_ms),
            }
        })
    }
}

/// Run the rule until it stops: the stop time and the decision.
fn run(silence: u32, frames: impl IntoIterator<Item = Frame>) -> Option<(u32, Decision)> {
    let mut rule = StopRule::new(Some(silence));
    frames.into_iter().find_map(|f| match rule.step(f) {
        Decision::Continue => None,
        stop @ Decision::Stop { .. } => Some((f.t_ms, stop)),
    })
}

fn stop(reason: StopReason, speech_end_ms: Option<u32>) -> Decision {
    Decision::Stop {
        reason,
        speech_end_ms,
    }
}

/// The largest gap on the frame grid that is shorter than the silence setting.
fn gap_below(silence: u32) -> u32 {
    (silence - 1) / FRAME_MS * FRAME_MS
}

/// The first frame time at or after `t`.
fn grid_up(t: u32) -> u32 {
    t.div_ceil(FRAME_MS) * FRAME_MS
}

#[test]
fn silence_setting_table() {
    for (raw, want) in [
        (None, 1000),
        (Some(0), 1000),
        (Some(599), 1000),
        (Some(600), 600),
        (Some(1000), 1000),
        (Some(1500), 1500),
        (Some(2000), 2000),
        (Some(2001), 1000),
        (Some(u32::MAX), 1000),
    ] {
        assert_eq!(silence_ms(raw), want, "raw {raw:?}");
        assert_eq!(StopRule::new(raw).silence_ms(), want, "raw {raw:?}");
    }
}

#[test]
fn rule_table() {
    for s in SETTINGS {
        let gap = gap_below(s);
        let rows: [(&str, Script, u32, Decision); 10] = [
            // VA-T2: no speech, no silence stop; stop at 30 s.
            (
                "no speech",
                Script::quiet(),
                30_000,
                stop(StopReason::NoSpeech, None),
            ),
            // VA-T3: stop after `s` of silence; the end is the last speech frame.
            (
                "silence",
                Script::quiet().speech(1008, 3008),
                grid_up(2992 + s),
                stop(StopReason::Silence, Some(2992)),
            ),
            // A pause shorter than `s` does not stop.
            (
                "short pause",
                Script::quiet()
                    .speech(1008, 2008)
                    .speech(2000 + gap, 4000 + gap),
                grid_up(3984 + gap + s),
                stop(StopReason::Silence, Some(3984 + gap)),
            ),
            // Speech that starts near 30 s is not a no-speech stop.
            (
                "late start",
                Script::quiet().speech(29_984, 31_008),
                grid_up(30_992 + s),
                stop(StopReason::Silence, Some(30_992)),
            ),
            // VA-T4: speech that does not end stops at 60 s.
            (
                "max length",
                Script::quiet().speech(512, 70_000),
                60_000,
                stop(StopReason::MaxLength, Some(60_000)),
            ),
            // VA-T4: 60 s also wins over a silence stop that is not complete.
            (
                "max length in silence",
                Script::quiet().speech(512, 59_808),
                60_000,
                stop(StopReason::MaxLength, Some(59_792)),
            ),
            // VA-T5: a press stops while the rule waits for speech.
            (
                "press before speech",
                Script::quiet().press(5008),
                5008,
                stop(StopReason::Press, None),
            ),
            // VA-T5: a press during speech; the press frame is a speech frame.
            (
                "press in speech",
                Script::quiet().speech(1008, 9008).press(4000),
                4000,
                stop(StopReason::Press, Some(4000)),
            ),
            // VA-T5: a press in a pause.
            (
                "press in pause",
                Script::quiet().speech(1008, 2008).press(2016),
                2016,
                stop(StopReason::Press, Some(2000)),
            ),
            // VA-T5: a press on the last frame wins over the 60 s stop.
            (
                "press at 60 s",
                Script::quiet().speech(512, 70_000).press(60_000),
                60_000,
                stop(StopReason::Press, Some(60_000)),
            ),
        ];
        for (name, script, want_t, want) in rows {
            assert_eq!(
                run(s, script.frames()),
                Some((want_t, want)),
                "{name}, silence {s}"
            );
        }
    }
}

#[test]
fn rule_keeps_the_speech_end() {
    let mut rule = StopRule::new(None);
    assert_eq!(rule.speech_end_ms(), None);
    let speech = Frame {
        t_ms: 100,
        speech: true,
        press: false,
    };
    assert_eq!(rule.step(speech), Decision::Continue);
    assert_eq!(rule.speech_end_ms(), Some(100));
    let quiet = Frame {
        t_ms: 116,
        speech: false,
        press: false,
    };
    assert_eq!(rule.step(quiet), Decision::Continue);
    assert_eq!(rule.speech_end_ms(), Some(100));
}

#[test]
fn time_that_goes_back_does_not_stop() {
    let mut rule = StopRule::new(None);
    let _ = rule.step(Frame {
        t_ms: 5000,
        speech: true,
        press: false,
    });
    let back = Frame {
        t_ms: 4000,
        speech: false,
        press: false,
    };
    assert_eq!(rule.step(back), Decision::Continue);
}

/// Frames with a random step, random speech runs and an optional press.
fn frames_strategy() -> impl Strategy<Value = Vec<Frame>> {
    (
        1u32..=64,
        prop::collection::vec((any::<bool>(), 1u32..400), 1..40),
        prop::option::of(0u32..5000),
    )
        .prop_map(|(step, runs, press_at)| {
            let mut flags = runs
                .iter()
                .flat_map(|&(speech, n)| (0..n).map(move |_| speech));
            (0..=70_000 / step)
                .enumerate()
                .map(|(i, k)| Frame {
                    t_ms: k * step,
                    speech: flags.next().unwrap_or(false),
                    press: press_at.is_some_and(|p| usize::try_from(p).unwrap() == i),
                })
                .collect()
        })
}

proptest! {
    #[test]
    fn never_longer_than_60_s(frames in frames_strategy(), raw in 0u32..3000) {
        // The first frame at or after 60 s; on the 16 ms grid this is 60 s exactly.
        let cap = frames.iter().map(|f| f.t_ms).find(|&t| t >= MAX_LENGTH_MS).unwrap();
        let (t, _) = run(raw, frames.iter().copied()).unwrap();
        prop_assert!(t <= cap);
    }

    #[test]
    fn no_silence_stop_before_speech(frames in frames_strategy(), raw in 0u32..3000) {
        let (t, decision) = run(raw, frames.iter().copied()).unwrap();
        if let Decision::Stop { reason: StopReason::Silence, speech_end_ms } = decision {
            let end = speech_end_ms.unwrap();
            prop_assert!(frames.iter().any(|f| f.speech && f.t_ms <= t));
            prop_assert!(t - end >= silence_ms(Some(raw)));
        }
    }

    #[test]
    fn speech_end_is_the_last_speech_frame(frames in frames_strategy(), raw in 0u32..3000) {
        let (t, decision) = run(raw, frames.iter().copied()).unwrap();
        let last = frames.iter().filter(|f| f.speech && f.t_ms <= t).map(|f| f.t_ms).max();
        let Decision::Stop { speech_end_ms, .. } = decision else {
            return Err(TestCaseError::fail("no stop"));
        };
        prop_assert_eq!(speech_end_ms, last);
    }

    #[test]
    fn out_of_range_setting_gives_the_default(
        raw in prop_oneof![0u32..MIN_SILENCE_MS, (MAX_SILENCE_MS + 1)..=u32::MAX]
    ) {
        prop_assert_eq!(silence_ms(Some(raw)), DEFAULT_SILENCE_MS);
        prop_assert_eq!(StopRule::new(Some(raw)).silence_ms(), DEFAULT_SILENCE_MS);
    }

    #[test]
    fn in_range_setting_is_kept(raw in MIN_SILENCE_MS..=MAX_SILENCE_MS) {
        prop_assert_eq!(silence_ms(Some(raw)), raw);
    }
}
