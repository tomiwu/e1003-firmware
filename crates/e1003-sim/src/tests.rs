use super::*;
use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::Gray4;

/// A new empty directory under the system temp dir for one test.
fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("e1003-sim-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn dot(fb: &mut FrameBuffer<Box<[u8]>>, x: i32, y: i32, level: u8) {
    fb.draw_iter([Pixel(Point::new(x, y), Gray4::new(level))])
        .unwrap();
}

#[test]
fn levels_map_to_full_range() {
    assert_eq!(gray4_to_gray8(0), 0);
    assert_eq!(gray4_to_gray8(8), 136);
    assert_eq!(gray4_to_gray8(15), 255);
}

#[test]
fn high_levels_are_clamped() {
    assert_eq!(gray4_to_gray8(16), 255);
    assert_eq!(gray4_to_gray8(u8::MAX), 255);
}

#[test]
fn render_png_is_an_8_bit_grey_png_of_the_frame() {
    let mut fb = FrameBuffer::new_boxed();
    dot(&mut fb, 0, 0, 0);
    dot(&mut fb, 1, 0, 1);
    let png = render_png(&fb);
    let img = image::load_from_memory_with_format(&png, ImageFormat::Png).unwrap();
    assert_eq!(img.color(), image::ColorType::L8);
    let img = img.into_luma8();
    assert_eq!(img.dimensions(), (1872, 1404));
    assert_eq!(img.get_pixel(0, 0).0, [0]);
    assert_eq!(img.get_pixel(1, 0).0, [17]);
    assert_eq!(img.get_pixel(2, 0).0, [255]);
}

#[test]
fn grey_bars_have_16_levels_from_black_to_white() {
    let fb = grey_bars();
    for n in 0..16u8 {
        let x = u16::from(n) * 117;
        assert_eq!(fb.pixel(x, 0), Some(Gray4::new(n)));
        assert_eq!(fb.pixel(x + 116, 1403), Some(Gray4::new(n)));
    }
}

#[test]
fn grey_bars_match_the_golden_snapshot() {
    assert_snapshot("grey_bars", &grey_bars());
}

#[test]
fn missing_golden_is_an_error() {
    let dir = temp_dir("missing");
    let err = check_snapshot(&dir, "none", &grey_bars(), false).unwrap_err();
    assert!(matches!(err, SnapshotError::Missing(_)));
    assert!(err.to_string().contains("UPDATE_SNAPSHOTS=1"));
}

#[test]
fn update_writes_a_golden_that_then_matches() {
    let dir = temp_dir("update");
    check_snapshot(&dir, "bars", &grey_bars(), true).unwrap();
    check_snapshot(&dir, "bars", &grey_bars(), false).unwrap();
    assert!(!dir.join("bars.diff.png").exists());
}

#[test]
fn mismatch_writes_a_diff_file_with_red_pixels() {
    let dir = temp_dir("mismatch");
    check_snapshot(&dir, "bars", &grey_bars(), true).unwrap();
    let mut changed = grey_bars();
    dot(&mut changed, 5, 7, 3);
    let err = check_snapshot(&dir, "bars", &changed, false).unwrap_err();
    let SnapshotError::Mismatch {
        changed: count,
        diff,
    } = &err
    else {
        panic!("expected a mismatch, got {err}");
    };
    assert_eq!(*count, 1);
    assert!(err.to_string().contains("1 pixels changed"));
    let diff = image::open(diff).unwrap().into_rgb8();
    assert_eq!(diff.get_pixel(5, 7).0, [255, 0, 0]);
    assert_eq!(diff.get_pixel(6, 7).0, [0, 0, 0]);
}

#[test]
fn a_golden_of_another_size_is_a_mismatch() {
    let small = GrayImage::from_pixel(2, 1, image::Luma([0]));
    let (image, count) = diff_image(&small, &to_gray_image(&grey_bars()));
    assert_eq!(count, 1872 * 1404 - 2);
    assert_eq!(image.get_pixel(0, 0).0, [0, 0, 0]);
}

#[test]
fn a_broken_golden_is_an_io_error() {
    let dir = temp_dir("broken");
    std::fs::write(dir.join("bad.png"), b"not a png").unwrap();
    let err = check_snapshot(&dir, "bad", &grey_bars(), false).unwrap_err();
    assert!(err.to_string().starts_with("snapshot file error"));
}
