//! Level math, log lines and the serial PCM frame format of the microphone test (#293).
//! Pure code: no I/O and no clock, so the host tests it with `rustc --test`.
//!
//! Frame format (one text line each, so the frames go through the serial console):
//! - `MICPCM BEGIN rate=16000 bits=16 channels=1 samples=<n>`
//! - `MICPCM <seq> <bytes> <hex> <sum>`: `seq` counts from 0; `hex` is the PCM in 16-bit
//!   little-endian; `sum` is the wrapping 16-bit sum of the payload bytes as 4 hex digits.
//! - `MICPCM END frames=<n> samples=<n>`
//!
//! `scripts/device/mic-test-capture.py` reads these lines and writes a WAV file.
use std::fmt::Write as _;

/// Sample rate of the PDM to PCM output.
pub const SAMPLE_RATE_HZ: u32 = 16_000;
/// Samples in one 100 ms level window.
pub const WINDOW_SAMPLES: usize = 1_600;
/// Samples in one serial frame.
pub const FRAME_SAMPLES: usize = 256;
/// First word of every frame line.
pub const FRAME_TAG: &str = "MICPCM";

/// The bar is empty at this level and below (dBFS).
const BAR_FLOOR_DB: f64 = -60.0;

/// The level of the microphone enable pin that turns the microphone on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnableLevel {
    /// High is on (the default, PRD OI-2).
    High,
    /// Low is on.
    Low,
}

impl EnableLevel {
    /// The level from the build value `E1003_MIC_ENABLE`: `low` gives [`EnableLevel::Low`],
    /// all other values and no value give [`EnableLevel::High`].
    #[must_use]
    pub fn from_build(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("low") => Self::Low,
            _ => Self::High,
        }
    }

    /// The log line for this level.
    #[must_use]
    pub fn line(self) -> &'static str {
        match self {
            Self::High => "mic-test enable=high",
            Self::Low => "mic-test enable=low",
        }
    }
}

/// The frame dump is on only when the build value `E1003_MIC_DUMP` is `1`.
#[must_use]
pub fn dump_on(raw: Option<&str>) -> bool {
    raw.map(str::trim) == Some("1")
}

/// Level statistics of a block of samples.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Levels {
    /// Number of samples.
    pub samples: usize,
    /// RMS with the DC offset removed.
    pub rms: u16,
    /// Largest absolute sample value.
    pub peak: u16,
    /// Samples at the full-scale limit (`i16::MIN` or `i16::MAX`).
    pub clipped: usize,
    /// Mean sample value (DC offset).
    pub dc: i16,
}

/// Computes the [`Levels`] of `samples`. No samples give all zero.
#[must_use]
// The mean of i16 values is in the i16 range; the RMS is 0 to 32768.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
pub fn levels(samples: &[i16]) -> Levels {
    if samples.is_empty() {
        return Levels::default();
    }
    let n = samples.len() as f64;
    let sum: i64 = samples.iter().map(|&s| i64::from(s)).sum();
    let squares: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let mean = sum as f64 / n;
    let variance = (squares / n - mean * mean).max(0.0);
    Levels {
        samples: samples.len(),
        rms: variance.sqrt().round() as u16,
        peak: samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0),
        clipped: samples
            .iter()
            .filter(|&&s| s == i16::MIN || s == i16::MAX)
            .count(),
        dc: mean.round() as i16,
    }
}

/// The log line of one 100 ms window that starts at `start_ms`.
#[must_use]
pub fn window_line(start_ms: u64, l: &Levels) -> String {
    format!("mic-test t={start_ms}ms rms={} peak={}", l.rms, l.peak)
}

/// The log line at the end of a recording.
#[must_use]
pub fn summary_line(l: &Levels) -> String {
    format!(
        "mic-test summary samples={} rms={} peak={} clipped={} dc={}",
        l.samples, l.rms, l.peak, l.clipped, l.dc
    )
}

/// Bar length in pixels for `rms`: linear in dBFS from -60 dB (0 px) to 0 dB (`full_px`).
#[must_use]
// The value is clamped to 0..=full_px.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn bar_px(rms: u16, full_px: u16) -> u16 {
    if rms == 0 {
        return 0;
    }
    let db = 20.0 * (f64::from(rms) / 32768.0).log10();
    let part = ((db - BAR_FLOOR_DB) / -BAR_FLOOR_DB).clamp(0.0, 1.0);
    (part * f64::from(full_px)).round() as u16
}

/// The whole second that a read from `before` to `after` samples crossed, when the
/// recording of `want` samples is not done yet. The countdown refreshes on each mark.
#[must_use]
pub fn second_mark(before: usize, after: usize, want: usize) -> Option<usize> {
    let rate = SAMPLE_RATE_HZ as usize;
    let second = after / rate;
    (second > before / rate && after < want).then_some(second)
}

/// Sets a rectangle of a packed 4bpp frame to black. `x` and `w` are rounded down to even
/// pixels, so the rectangle covers whole bytes. Parts outside `buf` are ignored.
pub fn fill_black(buf: &mut [u8], row_bytes: usize, x: usize, y: usize, w: usize, h: usize) {
    let (start, len) = (x / 2, w / 2);
    for row in buf.chunks_mut(row_bytes.max(1)).skip(y).take(h) {
        for byte in row.iter_mut().skip(start).take(len) {
            *byte = 0;
        }
    }
}

/// The first line of a dump.
#[must_use]
pub fn begin_line(samples: usize) -> String {
    format!("{FRAME_TAG} BEGIN rate={SAMPLE_RATE_HZ} bits=16 channels=1 samples={samples}")
}

/// The last line of a dump.
#[must_use]
pub fn end_line(frames: usize, samples: usize) -> String {
    format!("{FRAME_TAG} END frames={frames} samples={samples}")
}

fn checksum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)))
}

/// Encodes one frame line with the sequence number `seq`.
#[must_use]
pub fn encode_frame(seq: usize, samples: &[i16]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let hex = bytes.iter().fold(String::new(), |mut hex, b| {
        let _ = write!(hex, "{b:02x}");
        hex
    });
    format!(
        "{FRAME_TAG} {seq} {} {hex} {:04x}",
        bytes.len(),
        checksum(&bytes)
    )
}

/// The frame decoder. The firmware only encodes; `scripts/device/mic-test-capture.py` decodes
/// with the same rules, and the host tests check that encode and decode agree.
#[cfg(test)]
mod decode {
    use super::{FRAME_TAG, checksum};

    /// Why a frame line does not decode.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum FrameError {
        /// The line is not a frame line (other log line, `BEGIN` or `END`).
        NotFrame,
        /// A field is missing or is not a number.
        Field,
        /// The payload is not hex digits, or the byte count is odd or wrong.
        Payload,
        /// The checksum does not match.
        Checksum,
    }

    /// Decodes one frame line into its sequence number and samples.
    ///
    /// # Errors
    /// A [`FrameError`] when the line is not a valid frame line.
    pub fn decode_frame(line: &str) -> Result<(usize, Vec<i16>), FrameError> {
        let mut fields = line.split_whitespace();
        if fields.next() != Some(FRAME_TAG) {
            return Err(FrameError::NotFrame);
        }
        let seq = fields.next().ok_or(FrameError::Field)?;
        let seq: usize = seq.parse().map_err(|_| FrameError::NotFrame)?;
        let len: usize = number(fields.next(), 10)?;
        let hex = fields.next().ok_or(FrameError::Field)?;
        let sum = u16::try_from(number(fields.next(), 16)?).map_err(|_| FrameError::Field)?;
        let bytes = unhex(hex).ok_or(FrameError::Payload)?;
        if bytes.len() != len || !len.is_multiple_of(2) || fields.next().is_some() {
            return Err(FrameError::Payload);
        }
        if checksum(&bytes) != sum {
            return Err(FrameError::Checksum);
        }
        let mut samples = Vec::with_capacity(len / 2);
        push_le(&mut samples, &bytes, len / 2);
        Ok((seq, samples))
    }

    /// Appends the 16-bit little-endian samples in `bytes` to `pcm` until it has `want` samples.
    pub fn push_le(pcm: &mut Vec<i16>, bytes: &[u8], want: usize) {
        let room = want.saturating_sub(pcm.len());
        pcm.extend(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .take(room)
                .map(|&p| i16::from_le_bytes(p)),
        );
    }

    fn number(field: Option<&str>, radix: u32) -> Result<usize, FrameError> {
        field
            .and_then(|f| usize::from_str_radix(f, radix).ok())
            .ok_or(FrameError::Field)
    }

    fn unhex(hex: &str) -> Option<Vec<u8>> {
        if !hex.len().is_multiple_of(2) {
            return None;
        }
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::decode::{FrameError, decode_frame, push_le};
    use super::*;

    #[test]
    fn levels_of_a_square_wave() {
        let l = levels(&[1000, -1000, 1000, -1000]);
        assert_eq!(
            l,
            Levels {
                samples: 4,
                rms: 1000,
                peak: 1000,
                clipped: 0,
                dc: 0
            }
        );
    }

    #[test]
    fn dc_offset_is_not_in_the_rms() {
        let l = levels(&[300, 100, 300, 100]);
        assert_eq!((l.rms, l.dc, l.peak), (100, 200, 300));
        assert_eq!(levels(&[-50; 10]).dc, -50);
        assert_eq!(levels(&[-50; 10]).rms, 0);
    }

    #[test]
    fn clipped_samples_and_peak_at_full_scale() {
        let l = levels(&[i16::MIN, i16::MAX, 0, 12, i16::MAX - 1]);
        assert_eq!((l.clipped, l.peak), (2, 32768));
    }

    #[test]
    fn no_samples_give_zero_levels() {
        assert_eq!(levels(&[]), Levels::default());
    }

    #[test]
    fn log_lines_have_levels_only() {
        let l = levels(&[4, -4]);
        assert_eq!(window_line(300, &l), "mic-test t=300ms rms=4 peak=4");
        assert_eq!(
            summary_line(&l),
            "mic-test summary samples=2 rms=4 peak=4 clipped=0 dc=0"
        );
    }

    #[test]
    fn enable_level_defaults_to_high() {
        assert_eq!(EnableLevel::from_build(None), EnableLevel::High);
        assert_eq!(EnableLevel::from_build(Some("high")), EnableLevel::High);
        assert_eq!(EnableLevel::from_build(Some("x")), EnableLevel::High);
        assert_eq!(EnableLevel::from_build(Some(" LOW ")), EnableLevel::Low);
        assert_eq!(EnableLevel::High.line(), "mic-test enable=high");
        assert_eq!(EnableLevel::Low.line(), "mic-test enable=low");
    }

    #[test]
    fn dump_is_off_by_default() {
        assert!(!dump_on(None));
        assert!(!dump_on(Some("0")));
        assert!(dump_on(Some("1")));
    }

    #[test]
    fn bar_follows_dbfs() {
        assert_eq!(bar_px(0, 1000), 0);
        assert_eq!(bar_px(32, 1000), 0);
        assert_eq!(bar_px(32767, 1000), 1000);
        assert_eq!(bar_px(1036, 1000), 500);
    }

    #[test]
    fn fill_black_covers_whole_bytes_in_the_rect() {
        let mut buf = vec![0xFF; 12];
        fill_black(&mut buf, 4, 2, 1, 4, 2);
        assert_eq!(buf, [255, 255, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255]);
        fill_black(&mut buf, 4, 6, 2, 100, 100);
        assert_eq!(buf.get(11), Some(&0));
    }

    #[test]
    fn second_mark_is_given_once_per_whole_second_before_the_end() {
        assert_eq!(second_mark(15_900, 16_100, 80_000), Some(1));
        assert_eq!(second_mark(63_800, 64_312, 80_000), Some(4));
        assert_eq!(second_mark(16_100, 16_612, 80_000), None);
        assert_eq!(second_mark(0, 512, 80_000), None);
        assert_eq!(second_mark(79_900, 80_000, 80_000), None);
    }

    #[test]
    fn push_le_stops_at_the_wanted_count() {
        let mut pcm = vec![7];
        push_le(&mut pcm, &[0x01, 0x00, 0xFF, 0xFF, 0x00, 0x80, 0x05], 3);
        assert_eq!(pcm, [7, 1, -1]);
    }

    #[test]
    fn frame_has_a_fixed_text_form() {
        let line = encode_frame(3, &[1, -2, 0x1234]);
        assert_eq!(line, "MICPCM 3 6 0100feff3412 0244");
        assert_eq!(
            begin_line(3),
            "MICPCM BEGIN rate=16000 bits=16 channels=1 samples=3"
        );
        assert_eq!(end_line(1, 3), "MICPCM END frames=1 samples=3");
    }

    #[test]
    fn frame_round_trip() {
        let samples: Vec<i16> = (-128i16..128).map(|i| i * 97 - 900).collect();
        let line = encode_frame(41, &samples);
        assert_eq!(decode_frame(&line), Ok((41, samples)));
    }

    #[test]
    fn bad_frames_give_typed_errors() {
        assert_eq!(decode_frame("I (12) other log"), Err(FrameError::NotFrame));
        assert_eq!(decode_frame(&begin_line(3)), Err(FrameError::NotFrame));
        assert_eq!(decode_frame("MICPCM 3 6"), Err(FrameError::Field));
        assert_eq!(
            decode_frame("MICPCM 3 6 0100feff3412 zz"),
            Err(FrameError::Field)
        );
        assert_eq!(
            decode_frame("MICPCM 3 4 0100feff3412 0245"),
            Err(FrameError::Payload)
        );
        assert_eq!(
            decode_frame("MICPCM 3 6 0100feff34g2 0245"),
            Err(FrameError::Payload)
        );
        assert_eq!(
            decode_frame("MICPCM 3 5 0100feff341 0245"),
            Err(FrameError::Payload)
        );
        assert_eq!(
            decode_frame("MICPCM 3 6 0100feff3412 0245"),
            Err(FrameError::Checksum)
        );
    }
}
