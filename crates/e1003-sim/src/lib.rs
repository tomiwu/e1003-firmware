//! Host simulator helpers: PNG render of a frame, PNG snapshots and test patterns.
use std::fmt;
use std::path::{Path, PathBuf};

use e1003_core::framebuffer::{FrameBuffer, HEIGHT, WIDTH};
use image::{GrayImage, ImageFormat, Rgb, RgbImage};

pub mod app;
pub mod panel;
pub mod screen;

#[cfg(test)]
mod ask_tests;
#[cfg(test)]
mod gate1;
#[cfg(test)]
mod payment_qr;

pub use e1003_core::pattern::BAR_COUNT;

/// Converts a 4-bit grey level (0 = black, 15 = white) to an 8-bit grey value.
/// Levels above 15 are clamped to white.
#[must_use]
pub fn gray4_to_gray8(level: u8) -> u8 {
    level.min(15) * 17
}

/// The frame as an 8-bit grey image. A pixel value is the 4-bit level x 17.
///
/// # Panics
/// Never: a frame always has `WIDTH` x `HEIGHT` pixels.
#[must_use]
pub fn to_gray_image<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &FrameBuffer<B>) -> GrayImage {
    let pixels = fb
        .bytes()
        .iter()
        .flat_map(|b| [gray4_to_gray8(b >> 4), gray4_to_gray8(b & 0x0F)])
        .collect();
    GrayImage::from_raw(u32::from(WIDTH), u32::from(HEIGHT), pixels)
        .expect("a frame has WIDTH x HEIGHT pixels")
}

/// The frame as an 8-bit grey PNG file.
///
/// # Panics
/// Never for a valid frame: the PNG encoder writes into memory.
#[must_use]
pub fn render_png<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &FrameBuffer<B>) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    to_gray_image(fb)
        .write_to(&mut out, ImageFormat::Png)
        .expect("PNG encode into memory");
    out.into_inner()
}

/// The 16 grey bars test pattern on a new frame (see [`e1003_core::pattern::grey_bars`]).
#[must_use]
pub fn grey_bars() -> FrameBuffer<Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    e1003_core::pattern::grey_bars(&mut fb);
    fb
}

/// The default-build offline screen with no cache and no Wi-Fi (issue 104).
#[must_use]
pub fn offline_empty_nvs() -> FrameBuffer<Box<[u8]>> {
    use e1003_core::clock::DateTime;
    use e1003_core::contract::{Date, Time};
    use e1003_core::offline_screen::{OfflineView, draw};
    let view = OfflineView {
        utc: Some(DateTime {
            date: Date {
                year: 2031,
                month: 11,
                day: 10,
            },
            time: Time {
                hour: 16,
                minute: 35,
            },
            second: 0,
        }),
        offline: true,
        dot: false,
        battery: Some(80),
    };
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, view);
    fb
}

/// Why a snapshot check failed.
#[derive(Debug)]
pub enum SnapshotError {
    /// There is no golden file. Run with `UPDATE_SNAPSHOTS=1` to write it.
    Missing(PathBuf),
    /// The frame is different from the golden file. The diff file shows the changed pixels in red.
    Mismatch {
        /// Number of changed pixels.
        changed: usize,
        /// The diff file.
        diff: PathBuf,
    },
    /// A file could not be read, decoded or written.
    Io(String),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(p) => write!(f, "no golden {} (set UPDATE_SNAPSHOTS=1)", p.display()),
            Self::Mismatch { changed, diff } => {
                write!(f, "{changed} pixels changed, see {}", diff.display())
            }
            Self::Io(e) => write!(f, "snapshot file error: {e}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

fn io_err(e: impl fmt::Display) -> SnapshotError {
    SnapshotError::Io(e.to_string())
}

/// Compares the frame with `<dir>/<name>.png`. With `update`, writes the golden file.
///
/// # Errors
/// [`SnapshotError::Missing`] when there is no golden file, [`SnapshotError::Mismatch`]
/// after it writes `<dir>/<name>.diff.png`, [`SnapshotError::Io`] for file errors.
pub fn check_snapshot<B: AsRef<[u8]> + AsMut<[u8]>>(
    dir: &Path,
    name: &str,
    fb: &FrameBuffer<B>,
    update: bool,
) -> Result<(), SnapshotError> {
    let golden = dir.join(format!("{name}.png"));
    let actual = to_gray_image(fb);
    if update {
        std::fs::create_dir_all(dir).map_err(io_err)?;
        return actual
            .save_with_format(&golden, ImageFormat::Png)
            .map_err(io_err);
    }
    if !golden.exists() {
        return Err(SnapshotError::Missing(golden));
    }
    let expected = image::open(&golden).map_err(io_err)?.into_luma8();
    compare(&expected, &actual, &dir.join(format!("{name}.diff.png")))
}

fn compare(expected: &GrayImage, actual: &GrayImage, diff: &Path) -> Result<(), SnapshotError> {
    let changed =
        expected.dimensions() != actual.dimensions() || expected.as_raw() != actual.as_raw();
    if !changed {
        return Ok(());
    }
    let (image, count) = diff_image(expected, actual);
    image
        .save_with_format(diff, ImageFormat::Png)
        .map_err(io_err)?;
    Err(SnapshotError::Mismatch {
        changed: count,
        diff: diff.to_path_buf(),
    })
}

/// The actual frame in grey with the changed pixels in red, and the count of changed pixels.
/// A pixel that is outside the golden image counts as changed.
#[must_use]
pub fn diff_image(expected: &GrayImage, actual: &GrayImage) -> (RgbImage, usize) {
    let mut count = 0;
    let image = RgbImage::from_fn(actual.width(), actual.height(), |x, y| {
        let now = actual.get_pixel(x, y).0[0];
        if expected.get_pixel_checked(x, y).map(|p| p.0[0]) == Some(now) {
            Rgb([now, now, now])
        } else {
            count += 1;
            Rgb([255, 0, 0])
        }
    });
    (image, count)
}

/// Checks the frame against `crates/e1003-sim/snapshots/<name>.png`.
/// `UPDATE_SNAPSHOTS=1` writes the golden file instead.
///
/// # Panics
/// When the check fails. The message tells why.
pub fn assert_snapshot<B: AsRef<[u8]> + AsMut<[u8]>>(name: &str, fb: &FrameBuffer<B>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("snapshots");
    let update = std::env::var("UPDATE_SNAPSHOTS").is_ok_and(|v| v == "1");
    if let Err(e) = check_snapshot(&dir, name, fb, update) {
        panic!("snapshot {name}: {e}");
    }
}

#[cfg(test)]
mod tests;
