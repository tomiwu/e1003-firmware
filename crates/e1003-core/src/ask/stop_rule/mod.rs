//! When the recording stops (PRD voice-ask section 7, VA-T2 to VA-T5, VA-T3b; ADR 0010
//! decision 2). Pure code: the time, the VAD result and the button come in as values.

#[cfg(test)]
mod tests;

/// Default silence stop, in ms (VA-T3).
pub const DEFAULT_SILENCE_MS: u32 = 1000;

/// Smallest silence setting that is valid, in ms (VA-T3).
pub const MIN_SILENCE_MS: u32 = 600;

/// Largest silence setting that is valid, in ms (VA-T3).
pub const MAX_SILENCE_MS: u32 = 2000;

/// Longest wait for the start of speech, in ms (VA-T2).
pub const NO_SPEECH_MS: u32 = 30_000;

/// Maximum recording length, in ms (VA-T4).
pub const MAX_LENGTH_MS: u32 = 60_000;

/// The silence setting to use: `raw` when it is in 600-2000 ms, else the default 1000 ms.
/// A missing value (`None`) also gives the default.
#[must_use]
pub fn silence_ms(raw: Option<u32>) -> u32 {
    raw.filter(|ms| (MIN_SILENCE_MS..=MAX_SILENCE_MS).contains(ms))
        .unwrap_or(DEFAULT_SILENCE_MS)
}

/// One VAD frame (16 ms of audio).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    /// Time of the frame, in ms since the recording start.
    pub t_ms: u32,
    /// The VAD found speech in this frame.
    pub speech: bool,
    /// The right button was pressed during this frame.
    pub press: bool,
}

/// Why the recording stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// No speech in the first 30 s (VA-T2, VA-T6).
    NoSpeech,
    /// Silence after speech (VA-T3).
    Silence,
    /// The recording reached 60 s (VA-T4).
    MaxLength,
    /// A press of the right button (VA-T5).
    Press,
}

/// The result of one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// Record the next frame.
    Continue,
    /// Stop the recording.
    Stop {
        /// Why the recording stopped.
        reason: StopReason,
        /// Time of the last speech frame, in ms (VA-T3b); `None` when there was no speech.
        speech_end_ms: Option<u32>,
    },
}

/// The stop rule of one recording. Give it each frame in time order with [`StopRule::step`]
/// until it returns [`Decision::Stop`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopRule {
    silence_ms: u32,
    speech_end_ms: Option<u32>,
}

impl StopRule {
    /// A new rule. `raw_silence_ms` is the setting as stored; [`silence_ms`] checks it.
    #[must_use]
    pub fn new(raw_silence_ms: Option<u32>) -> Self {
        Self {
            silence_ms: silence_ms(raw_silence_ms),
            speech_end_ms: None,
        }
    }

    /// The silence setting in use, in ms.
    #[must_use]
    pub fn silence_ms(&self) -> u32 {
        self.silence_ms
    }

    /// Time of the last speech frame so far, in ms.
    #[must_use]
    pub fn speech_end_ms(&self) -> Option<u32> {
        self.speech_end_ms
    }

    /// Decide for one frame. A speech frame first moves the end of speech to its time. Then the
    /// rules apply in this order: a press (VA-T5), 60 s (VA-T4), then the wait for speech (VA-T2)
    /// or the silence stop (VA-T3).
    pub fn step(&mut self, frame: Frame) -> Decision {
        if frame.speech {
            self.speech_end_ms = Some(frame.t_ms);
        }
        match self.reason(frame) {
            Some(reason) => Decision::Stop {
                reason,
                speech_end_ms: self.speech_end_ms,
            },
            None => Decision::Continue,
        }
    }

    fn reason(&self, frame: Frame) -> Option<StopReason> {
        if frame.press {
            return Some(StopReason::Press);
        }
        if frame.t_ms >= MAX_LENGTH_MS {
            return Some(StopReason::MaxLength);
        }
        self.wait_reason(frame.t_ms)
    }

    /// Before speech: only the 30 s limit. After speech: the silence since the last speech frame.
    /// A time before the last speech frame counts as no silence.
    fn wait_reason(&self, t_ms: u32) -> Option<StopReason> {
        match self.speech_end_ms {
            None => (t_ms >= NO_SPEECH_MS).then_some(StopReason::NoSpeech),
            Some(end) => {
                (t_ms.saturating_sub(end) >= self.silence_ms).then_some(StopReason::Silence)
            }
        }
    }
}
