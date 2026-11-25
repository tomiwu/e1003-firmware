use std::collections::TryReserveError;

/// Sample rate of the recording.
pub const SAMPLE_RATE_HZ: u32 = 16_000;
/// Longest recording in seconds (the 60 s cap).
pub const MAX_SECONDS: usize = 60;
/// Bytes of the buffer of one ask (16-bit samples).
pub const BUFFER_BYTES: usize = MAX_SECONDS * SAMPLE_RATE_HZ as usize * 2;
/// Samples in the buffer of one ask.
pub const BUFFER_SAMPLES: usize = BUFFER_BYTES / 2;
/// Samples in one VAD frame.
pub const FRAME_SAMPLES: usize = 256;

/// What the frame consumer wants after a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// Record more.
    More,
    /// Stop the recording.
    Stop,
}

/// The PCM of one ask. Large reservations go to PSRAM (`CONFIG_SPIRAM_USE_MALLOC`).
#[derive(Debug)]
pub struct AskBuffer {
    pcm: Vec<i16>,
    limit: usize,
    handed: usize,
}

impl AskBuffer {
    /// Reserves the buffer of one ask ([`BUFFER_BYTES`]).
    ///
    /// # Errors
    /// The reservation failed (no free memory). This is not a panic.
    pub fn new() -> Result<Self, TryReserveError> {
        Self::with_samples(BUFFER_SAMPLES)
    }

    /// Reserves a buffer of `samples` samples.
    ///
    /// # Errors
    /// The reservation failed (no free memory). This is not a panic.
    pub fn with_samples(samples: usize) -> Result<Self, TryReserveError> {
        let mut pcm = Vec::new();
        pcm.try_reserve_exact(samples)?;
        Ok(Self {
            pcm,
            limit: samples,
            handed: 0,
        })
    }

    /// Reserved bytes.
    #[must_use]
    pub fn capacity_bytes(&self) -> usize {
        self.pcm.capacity() * 2
    }

    /// The stored samples.
    #[must_use]
    pub fn samples(&self) -> &[i16] {
        &self.pcm
    }

    /// True when no more samples fit.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.pcm.len() >= self.limit
    }

    /// Appends the 16-bit little-endian samples in `bytes` until the buffer is full, then
    /// gives each new whole frame to `on_frame` with the stored sample count at its end.
    /// The result is [`Flow::Stop`] when the buffer is full or `on_frame` stops; no frame
    /// goes to `on_frame` after a stop.
    pub fn push_le(
        &mut self,
        bytes: &[u8],
        on_frame: &mut dyn FnMut(usize, &[i16]) -> Flow,
    ) -> Flow {
        let room = self.limit.saturating_sub(self.pcm.len());
        let new = bytes.as_chunks::<2>().0.iter().take(room);
        self.pcm.extend(new.map(|&p| i16::from_le_bytes(p)));
        let mut flow = Flow::More;
        while flow == Flow::More
            && let Some(frame) = self.pcm.get(self.handed..self.handed + FRAME_SAMPLES)
        {
            self.handed += FRAME_SAMPLES;
            flow = on_frame(self.handed, frame);
        }
        if self.is_full() { Flow::Stop } else { flow }
    }

    /// Gives each chunk of `chunks` to [`Self::push_le`] and takes no more chunks after a
    /// [`Flow::Stop`]. The result is [`Flow::More`] when the chunks end first (the recorder
    /// stopped). The mic-test drains the microphone channel with this.
    #[cfg(any(test, feature = "mic-test"))]
    pub fn fill<C: AsRef<[u8]>>(
        &mut self,
        chunks: impl IntoIterator<Item = C>,
        on_frame: &mut dyn FnMut(usize, &[i16]) -> Flow,
    ) -> Flow {
        chunks
            .into_iter()
            .map(|chunk| self.push_le(chunk.as_ref(), on_frame))
            .find(|flow| *flow == Flow::Stop)
            .unwrap_or(Flow::More)
    }

    /// Frees the buffer (after the upload) and gives the freed bytes.
    #[must_use]
    pub fn free(self) -> usize {
        self.capacity_bytes()
    }
}

/// One timing point of an ask (VA-N2c). The `*Shown` points come after the refresh is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Press,
    FirstSample,
    SpeechStart,
    SpeechEnd,
    Stop,
    EndMarkerSent,
    WifiUp,
    UploadDone,
    TranscriptRx,
    QuestionShown,
    AnswerRx,
    AnswerShown,
}

/// The log line of `mark` at `ms` since boot. It has the name and the time only.
#[must_use]
pub fn mark_line(mark: Mark, ms: u64) -> String {
    let name = match mark {
        Mark::Press => "press",
        Mark::FirstSample => "first_sample",
        Mark::SpeechStart => "speech_start",
        Mark::SpeechEnd => "speech_end",
        Mark::Stop => "stop",
        Mark::EndMarkerSent => "end_marker_sent",
        Mark::WifiUp => "wifi_up",
        Mark::UploadDone => "upload_done",
        Mark::TranscriptRx => "transcript_rx",
        Mark::QuestionShown => "question_shown",
        Mark::AnswerRx => "answer_rx",
        Mark::AnswerShown => "answer_shown",
    };
    format!("ask {name} t_ms={ms}")
}

/// Ms since boot of the VAD frame time `frame_ms` of a recording whose first sample came at
/// `first_ms` since boot.
#[must_use]
pub fn audio_ms(first_ms: u64, frame_ms: u32) -> u64 {
    first_ms.saturating_add(u64::from(frame_ms))
}

/// The log line after the buffer reservation.
#[must_use]
pub fn reserve_line(bytes: usize, ms: u64) -> String {
    format!("ask buffer bytes={bytes} reserve_ms={ms}")
}

/// The log line after the buffer is freed.
#[must_use]
pub fn free_line(bytes: usize, samples: usize) -> String {
    format!("ask buffer freed bytes={bytes} samples={samples}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_timing_mark_has_its_va_n2c_line() {
        let marks = [
            (Mark::Press, "press"),
            (Mark::FirstSample, "first_sample"),
            (Mark::SpeechStart, "speech_start"),
            (Mark::SpeechEnd, "speech_end"),
            (Mark::Stop, "stop"),
            (Mark::EndMarkerSent, "end_marker_sent"),
            (Mark::WifiUp, "wifi_up"),
            (Mark::UploadDone, "upload_done"),
            (Mark::TranscriptRx, "transcript_rx"),
            (Mark::QuestionShown, "question_shown"),
            (Mark::AnswerRx, "answer_rx"),
            (Mark::AnswerShown, "answer_shown"),
        ];
        for (ms, (mark, name)) in (0u64..).step_by(250).zip(marks) {
            assert_eq!(mark_line(mark, ms), format!("ask {name} t_ms={ms}"));
        }
    }

    #[test]
    fn frame_time_counts_from_the_first_sample() {
        assert_eq!(audio_ms(412, 0), 412);
        assert_eq!(audio_ms(412, 1_600), 2_012);
        assert_eq!(audio_ms(u64::MAX, 16), u64::MAX);
    }

    fn le(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    #[test]
    fn ask_buffer_is_60_s_of_16_khz_mono_pcm() {
        assert_eq!(BUFFER_BYTES, 1_920_000);
        assert_eq!(BUFFER_SAMPLES, 960_000);
        assert_eq!(FRAME_SAMPLES, 256);
        let buf = AskBuffer::new().unwrap();
        assert_eq!(buf.capacity_bytes(), BUFFER_BYTES);
        assert!(buf.samples().is_empty());
        assert!(!buf.is_full());
    }

    #[test]
    fn failed_reservation_is_an_error() {
        assert!(AskBuffer::with_samples(usize::MAX).is_err());
    }

    #[test]
    fn whole_frames_go_to_the_consumer_in_order() {
        let mut buf = AskBuffer::with_samples(1024).unwrap();
        let pcm: Vec<i16> = (0..600).map(|i| i - 300).collect();
        let mut frames: Vec<(usize, Vec<i16>)> = Vec::new();
        let mut on_frame = |end: usize, f: &[i16]| {
            frames.push((end, f.to_vec()));
            Flow::More
        };
        assert_eq!(buf.push_le(&le(&pcm[..100]), &mut on_frame), Flow::More);
        assert_eq!(buf.push_le(&le(&pcm[100..]), &mut on_frame), Flow::More);
        assert_eq!(buf.samples(), &pcm[..]);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], (256, pcm[..256].to_vec()));
        assert_eq!(frames[1], (512, pcm[256..512].to_vec()));
    }

    #[test]
    fn odd_trailing_byte_is_dropped() {
        let mut buf = AskBuffer::with_samples(8).unwrap();
        let mut on_frame = |_: usize, _: &[i16]| Flow::More;
        buf.push_le(&[0x01, 0x00, 0xFF, 0xFF, 0x05], &mut on_frame);
        assert_eq!(buf.samples(), &[1, -1]);
    }

    #[test]
    fn full_buffer_stops_and_keeps_only_its_limit() {
        let mut buf = AskBuffer::with_samples(300).unwrap();
        let mut count = 0;
        let mut on_frame = |_: usize, _: &[i16]| {
            count += 1;
            Flow::More
        };
        assert_eq!(buf.push_le(&le(&[7; 400]), &mut on_frame), Flow::Stop);
        assert!(buf.is_full());
        assert_eq!(buf.samples().len(), 300);
        assert_eq!(buf.push_le(&le(&[7; 4]), &mut on_frame), Flow::Stop);
        assert_eq!(buf.samples().len(), 300);
        assert_eq!(count, 1);
    }

    #[test]
    fn consumer_stop_ends_the_frames() {
        let mut buf = AskBuffer::with_samples(2048).unwrap();
        let mut ends = Vec::new();
        let mut on_frame = |end: usize, _: &[i16]| {
            ends.push(end);
            if end >= 512 { Flow::Stop } else { Flow::More }
        };
        assert_eq!(buf.push_le(&le(&[1; 1024]), &mut on_frame), Flow::Stop);
        assert_eq!(ends, [256, 512]);
    }

    #[test]
    fn fill_takes_chunks_only_until_the_stop() {
        let mut buf = AskBuffer::with_samples(2048).unwrap();
        let mut pulled = 0;
        let chunks = std::iter::repeat_with(|| {
            pulled += 1;
            le(&[2; 256])
        })
        .take(8);
        let mut on_frame = |end: usize, _: &[i16]| {
            if end >= 512 { Flow::Stop } else { Flow::More }
        };
        assert_eq!(buf.fill(chunks, &mut on_frame), Flow::Stop);
        assert_eq!(pulled, 2);
        assert_eq!(buf.samples().len(), 512);
    }

    #[test]
    fn fill_gives_more_when_the_chunks_end_first() {
        let mut buf = AskBuffer::with_samples(2048).unwrap();
        let chunks = vec![le(&[1; 100]), le(&[1; 100])];
        assert_eq!(buf.fill(chunks, &mut |_, _| Flow::More), Flow::More);
        assert_eq!(buf.samples().len(), 200);
    }

    #[test]
    fn free_gives_the_reserved_bytes() {
        let mut buf = AskBuffer::with_samples(10).unwrap();
        buf.push_le(&le(&[3; 4]), &mut |_, _| Flow::More);
        assert_eq!(buf.free(), 20);
    }

    #[test]
    fn log_lines_have_sizes_and_times_only() {
        assert_eq!(mark_line(Mark::Press, 88), "ask press t_ms=88");
        assert_eq!(
            mark_line(Mark::FirstSample, 412),
            "ask first_sample t_ms=412"
        );
        assert_eq!(
            reserve_line(BUFFER_BYTES, 3),
            "ask buffer bytes=1920000 reserve_ms=3"
        );
        assert_eq!(
            free_line(BUFFER_BYTES, 80_128),
            "ask buffer freed bytes=1920000 samples=80128"
        );
    }
}
