use super::*;
use crate::ask::stop_rule::StopReason;
use alloc::rc::Rc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

/// A fake predictor: the scores come from a table, one per frame; after the table, 0.
struct Table {
    scores: Vec<f32>,
    next: usize,
}

impl Predictor for Table {
    fn reset(&mut self) {
        self.next = 0;
    }

    fn normalize(&self, _features: &mut [f32]) {}

    fn predict(&mut self, _features: &[f32], _buffer: &mut [f32]) -> f32 {
        let score = self.scores.get(self.next).copied().unwrap_or(0.0);
        self.next += 1;
        score
    }
}

fn table(scores: &[f32], config: Config) -> Vad<Table> {
    Vad::with_predictor(
        Table {
            scores: scores.to_vec(),
            next: 0,
        },
        config,
    )
}

/// A fake predictor that logs the sum of the features of each frame and gives 0.
struct Log(Rc<RefCell<Vec<f32>>>);

impl Predictor for Log {
    fn reset(&mut self) {}

    fn normalize(&self, _features: &mut [f32]) {}

    fn predict(&mut self, features: &[f32], _buffer: &mut [f32]) -> f32 {
        self.0.borrow_mut().push(features.iter().sum());
        0.0
    }
}

/// Push one frame of samples per score; the speech result of each frame.
fn speech_per_frame(vad: &mut Vad<Table>, frames: usize) -> Vec<bool> {
    let mut rule = StopRule::new(None);
    let silence = [0i16; FRAME_SAMPLES];
    (0..frames)
        .map(|_| {
            let t_ms = vad.frames() * FRAME_MS;
            assert_eq!(vad.push(&silence, false, &mut rule), Decision::Continue);
            rule.speech_end_ms() == Some(t_ms)
        })
        .collect()
}

/// A 500 Hz sine at 16 kHz, from the recurrence y[n] = 2 cos(w) y[n-1] - y[n-2] (no `libm`).
fn tone(len: usize, amplitude: f32) -> Vec<i16> {
    let cos_w = 0.980_785_3_f32; // cos(pi / 16)
    let sin_w = 0.195_090_32_f32; // sin(pi / 16)
    let (mut prev, mut cur) = (0.0f32, amplitude * sin_w);
    let mut out = vec![0i16];
    while out.len() < len {
        // The amplitude is at most 16000, so the value fits in i16.
        #[allow(clippy::cast_possible_truncation)]
        out.push(cur as i16);
        (prev, cur) = (cur, 2.0 * cos_w * cur - prev);
    }
    out
}

#[test]
fn default_config() {
    let config = Config::default();
    assert!((config.threshold - DEFAULT_THRESHOLD).abs() < f32::EPSILON);
    assert_eq!(config.hangover_frames, DEFAULT_HANGOVER_FRAMES);
    assert!((DEFAULT_THRESHOLD - 0.5).abs() < f32::EPSILON);
    assert_eq!(DEFAULT_HANGOVER_FRAMES, 3);
}

#[test]
fn framing_keeps_the_rest_for_the_next_call() {
    let mut vad = table(&[], Config::default());
    let mut rule = StopRule::new(None);
    for (len, frames) in [
        (100, 0),
        (0, 0),
        (155, 0),
        (1, 1),
        (300, 2),
        (468, 4),
        (256, 5),
    ] {
        assert_eq!(
            vad.push(&vec![0; len], false, &mut rule),
            Decision::Continue
        );
        assert_eq!(vad.frames(), frames, "after {len} samples");
    }
}

#[test]
fn framing_does_not_depend_on_the_chunk_size() {
    let samples = tone(10 * FRAME_SAMPLES + 77, 8000.0);
    let mut logs = Vec::new();
    for chunk in [samples.len(), 256, 7, 1000] {
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut vad = Vad::with_predictor(Log(Rc::clone(&log)), Config::default());
        let mut rule = StopRule::new(None);
        for part in samples.chunks(chunk) {
            assert_eq!(vad.push(part, false, &mut rule), Decision::Continue);
        }
        assert_eq!(vad.frames(), 10);
        logs.push(log.borrow().clone());
    }
    assert_eq!(logs.first().map(Vec::len), Some(10));
    assert!(logs.windows(2).all(|w| w.first() == w.last()));
}

#[test]
fn threshold_table() {
    let config = Config {
        threshold: 0.5,
        hangover_frames: 0,
    };
    let scores = [0.0, 0.49, 0.5, 0.51, 1.0, 0.2, f32::NAN, -1.0];
    let want = [false, false, true, true, true, false, false, false];
    let mut vad = table(&scores, config);
    assert_eq!(speech_per_frame(&mut vad, scores.len()), want);

    let config = Config {
        threshold: 0.8,
        hangover_frames: 0,
    };
    let mut vad = table(&[0.5, 0.79, 0.8, 0.9], config);
    assert_eq!(speech_per_frame(&mut vad, 4), [false, false, true, true]);
}

#[test]
fn hangover_table() {
    let s = 0.9;
    let q = 0.1;
    let scores = [q, s, q, q, q, q, q, s, q, s, q, q, q, q];
    for (hangover, want) in [
        (0, [0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]),
        (3, [0, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 1, 0]),
        (1, [0, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0]),
    ] {
        let config = Config {
            threshold: 0.5,
            hangover_frames: hangover,
        };
        let mut vad = table(&scores, config);
        let want: Vec<bool> = want.iter().map(|&w| w == 1).collect();
        assert_eq!(
            speech_per_frame(&mut vad, scores.len()),
            want,
            "hangover {hangover}"
        );
    }
}

#[test]
fn hangover_does_not_start_speech() {
    let mut vad = table(&[0.1; 8], Config::default());
    assert_eq!(speech_per_frame(&mut vad, 8), [false; 8]);
}

#[test]
fn frames_feed_the_stop_rule() {
    // Speech in frames 0-9, then silence: the speech end is frame 12 (hangover 3), and the
    // rule stops 1000 ms later, on the frame grid.
    let mut scores = vec![0.9; 10];
    scores.resize(200, 0.0);
    let mut vad = table(&scores, Config::default());
    let mut rule = StopRule::new(None);
    let samples = vec![0i16; 200 * FRAME_SAMPLES];
    let want = Decision::Stop {
        reason: StopReason::Silence,
        speech_end_ms: Some(12 * FRAME_MS),
    };
    assert_eq!(vad.push(&samples, false, &mut rule), want);
    // 192 + 1000 = 1192 ms; the first frame at or after it is 1200 ms (frame 75).
    assert_eq!(vad.frames(), 76);
}

#[test]
fn press_goes_to_the_next_frame() {
    let mut vad = table(&[], Config::default());
    let mut rule = StopRule::new(None);
    assert_eq!(vad.push(&[0; 300], false, &mut rule), Decision::Continue);
    // The press comes with too few samples for a frame; the next frame carries it.
    assert_eq!(vad.push(&[0; 100], true, &mut rule), Decision::Continue);
    let want = Decision::Stop {
        reason: StopReason::Press,
        speech_end_ms: None,
    };
    assert_eq!(vad.push(&[0; 112], false, &mut rule), want);
    assert_eq!(vad.frames(), 2);
}

#[test]
fn reset_starts_a_new_recording() {
    let mut vad = table(&[0.9, 0.9], Config::default());
    let mut rule = StopRule::new(None);
    let _ = vad.push(&[0; 300], true, &mut rule);
    vad.reset();
    assert_eq!(vad.frames(), 0);
    // The table starts again, the rest and the press are gone.
    let mut rule = StopRule::new(None);
    assert_eq!(vad.push(&[0; 255], false, &mut rule), Decision::Continue);
    assert_eq!(vad.frames(), 0);
    assert_eq!(vad.push(&[0; 1], false, &mut rule), Decision::Continue);
    assert_eq!(rule.speech_end_ms(), Some(0));
}

/// Run `samples` through the real detector; the speech end the rule found.
fn default_speech(samples: &[i16]) -> Option<u32> {
    let mut vad = Vad::new_default();
    let mut rule = StopRule::new(None);
    for part in samples.chunks(1000) {
        assert_eq!(vad.push(part, false, &mut rule), Decision::Continue);
    }
    rule.speech_end_ms()
}

#[test]
fn default_predictor_silence_and_tone_are_not_speech() {
    let two_s = 2 * 16_000;
    assert_eq!(default_speech(&vec![0; two_s]), None, "silence");
    assert_eq!(default_speech(&tone(two_s, 8000.0)), None, "tone");
}
