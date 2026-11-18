//! Voice activity detection for the stop rule (PRD voice-ask VA-F4, VA-D3; ADR 0010 decision 2).
//! Pure code: the firmware gives the 16 kHz mono PCM samples as values.
//!
//! [`Vad`] cuts the samples into frames of [`FRAME_SAMPLES`] (16 ms) and keeps the rest for the
//! next call. The earshot detector gives a score 0..1 for each frame. A score at or above the
//! threshold is speech; a short hangover keeps the next frames as speech too, so a short dip
//! does not cut a word. Each frame then goes to [`StopRule::step`].

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::ask::stop_rule::{Decision, Frame, StopRule};

pub use earshot::{DefaultPredictor, Predictor};

use earshot::Detector;

#[cfg(test)]
mod tests;

/// Samples in one VAD frame (16 ms at 16 kHz). earshot takes exactly this length.
pub const FRAME_SAMPLES: usize = 256;

/// Length of one VAD frame, in ms.
pub const FRAME_MS: u32 = 16;

/// Default speech threshold for the earshot score.
pub const DEFAULT_THRESHOLD: f32 = 0.5;

/// Default hangover: frames under the threshold after speech that still count as speech.
pub const DEFAULT_HANGOVER_FRAMES: u8 = 3;

/// Settings of the speech decision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// A score at or above this value is speech.
    pub threshold: f32,
    /// Frames under the threshold after a speech frame that still count as speech.
    pub hangover_frames: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            threshold: DEFAULT_THRESHOLD,
            hangover_frames: DEFAULT_HANGOVER_FRAMES,
        }
    }
}

/// The VAD of one recording. Give it the samples in time order with [`Vad::push`].
pub struct Vad<P: Predictor = DefaultPredictor> {
    /// About 8 KiB of state, so it stays on the heap.
    detector: Box<Detector<P>>,
    config: Config,
    /// Samples that do not fill a frame yet.
    rest: Vec<i16>,
    /// Hangover frames left after the last speech frame.
    hangover_left: u8,
    /// A press that no frame has carried yet.
    press: bool,
    frames: u32,
}

impl Vad<DefaultPredictor> {
    /// A VAD with the earshot default model and the default [`Config`].
    #[must_use]
    pub fn new_default() -> Self {
        Self::with_predictor(DefaultPredictor::new(), Config::default())
    }
}

impl<P: Predictor> Vad<P> {
    /// A VAD with `predictor` (tests use a fake) and `config`.
    ///
    /// earshot 1.2.2 has no `new_boxed` without `std`, so the detector (about 8 KiB) is built
    /// on the stack and then moved to the heap.
    #[must_use]
    pub fn with_predictor(predictor: P, config: Config) -> Self {
        Self {
            detector: Box::new(Detector::new(predictor)),
            config,
            rest: Vec::with_capacity(FRAME_SAMPLES),
            hangover_left: 0,
            press: false,
            frames: 0,
        }
    }

    /// Frames done since the start (or since [`Vad::reset`]).
    #[must_use]
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Clear all state for a new recording.
    pub fn reset(&mut self) {
        self.detector.reset();
        self.rest.clear();
        self.hangover_left = 0;
        self.press = false;
        self.frames = 0;
    }

    /// Add `samples` and give each full frame to `rule`. `press` is a press of the right button
    /// since the last call; the next frame carries it. Returns the first [`Decision::Stop`];
    /// the samples after it are not used. Frame `k` has the time `k * 16` ms.
    pub fn push(&mut self, samples: &[i16], press: bool, rule: &mut StopRule) -> Decision {
        self.press |= press;
        let mut left = samples;
        while !left.is_empty() {
            left = self.fill(left);
            let decision = self.frame(rule);
            if decision != Decision::Continue {
                return decision;
            }
        }
        Decision::Continue
    }

    /// Move samples into `rest` until it holds a full frame. Returns the samples that are left.
    fn fill<'a>(&mut self, samples: &'a [i16]) -> &'a [i16] {
        let take = FRAME_SAMPLES
            .saturating_sub(self.rest.len())
            .min(samples.len());
        let (head, tail) = samples.split_at(take);
        self.rest.extend_from_slice(head);
        tail
    }

    /// When `rest` holds a full frame: score it and step the rule.
    fn frame(&mut self, rule: &mut StopRule) -> Decision {
        if self.rest.len() < FRAME_SAMPLES {
            return Decision::Continue;
        }
        let score = self.detector.predict_i16(&self.rest);
        self.rest.clear();
        let frame = Frame {
            t_ms: self.frames.saturating_mul(FRAME_MS),
            speech: self.speech(score),
            press: core::mem::take(&mut self.press),
        };
        self.frames = self.frames.saturating_add(1);
        rule.step(frame)
    }

    /// The threshold and the hangover. A score that is not a number is not speech.
    fn speech(&mut self, score: f32) -> bool {
        if score >= self.config.threshold {
            self.hangover_left = self.config.hangover_frames;
            return true;
        }
        let hangover = self.hangover_left > 0;
        self.hangover_left = self.hangover_left.saturating_sub(1);
        hangover
    }
}
