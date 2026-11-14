//! Clean-room `no_std` driver for the ITE IT8951 e-paper controller (ADR 0002).
//!
//! The crate has the panel geometry, area validation, the ready-pin wait and the SPI
//! [`transport`]. The `mock` feature adds the `testing` module.
#![no_std]
#![forbid(unsafe_code)]

pub mod display;
pub mod driver;
pub mod image;
pub mod partial;
pub mod power;
pub mod session;
pub mod split_bus;
pub mod transport;
pub mod up1sr;
pub mod vcom;
pub mod window;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod replay;

#[cfg(any(test, feature = "mock"))]
pub mod testing;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::InputPin;

/// Panel width in pixels (reTerminal E1003).
pub const PANEL_WIDTH: u16 = 1872;
/// Panel height in pixels (reTerminal E1003).
pub const PANEL_HEIGHT: u16 = 1404;

/// A rectangle on the panel, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Left edge.
    pub x: u16,
    /// Top edge.
    pub y: u16,
    /// Width.
    pub w: u16,
    /// Height.
    pub h: u16,
}

/// Reasons why an area is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaError {
    /// Width or height is zero.
    Empty,
    /// The area goes past the panel edge.
    OutOfBounds,
    /// The left edge or the width is not a multiple of 4 pixels.
    Misaligned,
}

impl core::fmt::Display for AreaError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Empty => f.write_str("area is empty"),
            Self::OutOfBounds => f.write_str("area is outside the panel"),
            Self::Misaligned => f.write_str("area x and width must be multiples of 4"),
        }
    }
}

impl core::error::Error for AreaError {}

impl Area {
    /// Makes an area and checks that it is not empty, fits the panel and is aligned.
    ///
    /// The left edge and the width must be multiples of 4 pixels. The checks run in this
    /// order: empty, bounds, alignment.
    ///
    /// # Errors
    /// [`AreaError::Empty`] for a zero size, [`AreaError::OutOfBounds`] past the edge,
    /// [`AreaError::Misaligned`] when `x` or `w` is not a multiple of 4.
    pub fn new(x: u16, y: u16, w: u16, h: u16) -> Result<Self, AreaError> {
        if w == 0 || h == 0 {
            return Err(AreaError::Empty);
        }
        let fits_x = u32::from(x) + u32::from(w) <= u32::from(PANEL_WIDTH);
        let fits_y = u32::from(y) + u32::from(h) <= u32::from(PANEL_HEIGHT);
        if !(fits_x && fits_y) {
            return Err(AreaError::OutOfBounds);
        }
        if !x.is_multiple_of(4) || !w.is_multiple_of(4) {
            return Err(AreaError::Misaligned);
        }
        Ok(Self { x, y, w, h })
    }

    /// Number of pixels in the area.
    #[must_use]
    pub fn pixel_count(&self) -> u32 {
        u32::from(self.w) * u32::from(self.h)
    }

    /// The same area mirrored on the X axis of the panel: the left edge becomes
    /// `PANEL_WIDTH - x - w`. A mirrored panel needs this for the load and the display
    /// command. The size does not change. A mirrored valid area is valid.
    #[must_use]
    pub fn mirror_x(self) -> Self {
        Self {
            x: PANEL_WIDTH.saturating_sub(self.x.saturating_add(self.w)),
            ..self
        }
    }
}

/// Reasons why the wait for the ready pin (HRDY) failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitError<E> {
    /// The pin read failed.
    Pin(E),
    /// The controller did not set the ready pin high in time.
    Timeout,
}

/// Waits until the ready pin (HRDY) is high. HRDY high means that the controller can
/// accept the next command.
///
/// The function reads the pin, then waits `poll_us` microseconds, at most `max_polls` times.
///
/// # Errors
/// [`WaitError::Pin`] when a pin read fails, [`WaitError::Timeout`] when the pin stays low.
pub fn wait_ready<P: InputPin, D: DelayNs>(
    ready: &mut P,
    delay: &mut D,
    poll_us: u32,
    max_polls: u32,
) -> Result<(), WaitError<P::Error>> {
    for _ in 0..max_polls {
        if ready.is_high().map_err(WaitError::Pin)? {
            return Ok(());
        }
        delay.delay_us(poll_us);
    }
    Err(WaitError::Timeout)
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use core::convert::Infallible;
    use std::string::ToString;

    /// A fake ready pin: it is low for `low_reads` reads, then high.
    struct FakePin {
        low_reads: u32,
        fail: bool,
    }

    #[derive(Debug, PartialEq)]
    struct PinFault;

    impl embedded_hal::digital::Error for PinFault {
        fn kind(&self) -> embedded_hal::digital::ErrorKind {
            embedded_hal::digital::ErrorKind::Other
        }
    }

    impl embedded_hal::digital::ErrorType for FakePin {
        type Error = PinFault;
    }

    impl InputPin for FakePin {
        fn is_high(&mut self) -> Result<bool, PinFault> {
            if self.fail {
                return Err(PinFault);
            }
            if self.low_reads == 0 {
                Ok(true)
            } else {
                self.low_reads -= 1;
                Ok(false)
            }
        }

        fn is_low(&mut self) -> Result<bool, PinFault> {
            self.is_high().map(|high| !high)
        }
    }

    /// A fake delay that adds up the waited time.
    #[derive(Default)]
    struct FakeDelay {
        total_ns: u64,
        calls_ns: std::vec::Vec<u32>,
    }

    impl DelayNs for FakeDelay {
        fn delay_ns(&mut self, ns: u32) {
            self.total_ns += u64::from(ns);
            self.calls_ns.push(ns);
        }
    }

    #[test]
    fn ready_pin_high_returns_at_once() {
        let mut pin = FakePin {
            low_reads: 0,
            fail: false,
        };
        let mut delay = FakeDelay::default();
        assert_eq!(wait_ready(&mut pin, &mut delay, 10, 5), Ok(()));
        assert_eq!(delay.total_ns, 0);
    }

    #[test]
    fn ready_pin_goes_high_after_polls() {
        let mut pin = FakePin {
            low_reads: 3,
            fail: false,
        };
        let mut delay = FakeDelay::default();
        assert_eq!(wait_ready(&mut pin, &mut delay, 10, 5), Ok(()));
        assert_eq!(delay.total_ns, 30_000);
    }

    #[test]
    fn each_poll_waits_the_configured_period() {
        let mut pin = FakePin {
            low_reads: 4,
            fail: false,
        };
        let mut delay = FakeDelay::default();
        assert_eq!(wait_ready(&mut pin, &mut delay, 1000, 9), Ok(()));
        assert_eq!(delay.calls_ns, std::vec![1_000_000; 4]);
    }

    #[test]
    fn ready_pin_low_too_long_times_out() {
        let mut pin = FakePin {
            low_reads: 10,
            fail: false,
        };
        let mut delay = FakeDelay::default();
        assert_eq!(
            wait_ready(&mut pin, &mut delay, 10, 5),
            Err(WaitError::Timeout)
        );
        assert_eq!(delay.total_ns, 50_000);
    }

    #[test]
    fn pin_fault_is_reported() {
        let mut pin = FakePin {
            low_reads: 0,
            fail: true,
        };
        let mut delay = FakeDelay::default();
        assert_eq!(
            wait_ready(&mut pin, &mut delay, 10, 5),
            Err(WaitError::Pin(PinFault))
        );
    }

    #[test]
    fn fake_pin_low_is_inverse_of_high() {
        let mut pin = FakePin {
            low_reads: 1,
            fail: false,
        };
        assert_eq!(pin.is_low(), Ok(true));
        assert_eq!(pin.is_low(), Ok(false));
        assert_eq!(
            embedded_hal::digital::Error::kind(&PinFault),
            embedded_hal::digital::ErrorKind::Other
        );
    }

    #[test]
    fn infallible_pin_type_compiles() {
        let e: WaitError<Infallible> = WaitError::Timeout;
        assert_eq!(e, WaitError::Timeout);
    }

    #[test]
    fn full_panel_is_valid() {
        let a = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT).unwrap();
        assert_eq!(a.pixel_count(), 1872 * 1404);
    }

    #[test]
    fn empty_area_is_rejected() {
        assert_eq!(Area::new(10, 10, 0, 5), Err(AreaError::Empty));
        assert_eq!(Area::new(10, 10, 5, 0), Err(AreaError::Empty));
    }

    #[test]
    fn area_past_edge_is_rejected() {
        assert_eq!(Area::new(1, 0, PANEL_WIDTH, 1), Err(AreaError::OutOfBounds));
        assert_eq!(
            Area::new(0, 1, 1, PANEL_HEIGHT),
            Err(AreaError::OutOfBounds)
        );
        assert_eq!(
            Area::new(u16::MAX, 0, u16::MAX, 1),
            Err(AreaError::OutOfBounds)
        );
    }

    #[test]
    fn misaligned_area_is_rejected() {
        assert_eq!(Area::new(1, 0, 4, 1), Err(AreaError::Misaligned));
        assert_eq!(Area::new(2, 0, 4, 1), Err(AreaError::Misaligned));
        assert_eq!(Area::new(0, 0, 6, 1), Err(AreaError::Misaligned));
        assert_eq!(Area::new(4, 3, 8, 1).unwrap().x, 4);
        assert_eq!(Area::new(0, 1, 4, 1).unwrap().y, 1);
    }

    proptest::proptest! {
        #[test]
        fn aligned_areas_inside_panel_are_accepted(
            xq in 0..PANEL_WIDTH / 4, wq in 1..=PANEL_WIDTH / 4, y in 0..PANEL_HEIGHT, h in 1..=PANEL_HEIGHT,
        ) {
            let (x, w) = (xq * 4, wq * 4);
            let fits = x + w <= PANEL_WIDTH && y + h <= PANEL_HEIGHT;
            proptest::prop_assert_eq!(Area::new(x, y, w, h).is_ok(), fits);
        }

        #[test]
        fn unaligned_x_or_w_never_passes(x in 0..PANEL_WIDTH, w in 1..64_u16, y in 0..8_u16) {
            let result = Area::new(x, y, w, 1);
            if (x % 4 != 0 || w % 4 != 0) && x + w <= PANEL_WIDTH {
                proptest::prop_assert_eq!(result, Err(AreaError::Misaligned));
            }
        }
    }

    #[test]
    fn errors_have_text() {
        assert_eq!(
            AreaError::Misaligned.to_string(),
            "area x and width must be multiples of 4"
        );
        assert_eq!(AreaError::Empty.to_string(), "area is empty");
        assert_eq!(
            AreaError::OutOfBounds.to_string(),
            "area is outside the panel"
        );
    }
}
