use super::*;
use crate::framebuffer::{FrameBuffer, HEIGHT, WIDTH};
use alloc::format;
use alloc::vec::Vec;

fn capture(window_rms: u16) -> Capture {
    Capture {
        recording: 2,
        window_rms,
        rms: 41,
        peak: 4660,
        clipped: 0,
        threshold: MIC_HEARD_RMS,
    }
}

fn ink_rows(screen: Screen) -> Vec<u16> {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, screen);
    (0..HEIGHT)
        .filter(|&y| (0..WIDTH).any(|x| fb.pixel(x, y) != Some(Gray4::WHITE)))
        .collect()
}

#[test]
fn button_pins_match_hardware() {
    assert_eq!((BUTTON_REFRESH, BUTTON_RIGHT, BUTTON_LEFT), (3, 4, 5));
}

#[test]
fn screen_texts_match_the_issue() {
    assert_eq!(TEXT_PRESS, "PRESS RIGHT BUTTON");
    assert_eq!(TEXT_PRESS_SUB, "to record 5 seconds");
    assert_eq!(TEXT_RECORDING, "RECORDING");
    assert_eq!(TEXT_AGAIN, "PRESS RIGHT BUTTON AGAIN");
    assert_eq!(
        format!("{TEXT_SLEEPING} - {TEXT_SLEEPING_SUB}"),
        "SLEEPING - press right button to wake"
    );
    assert_eq!((TEXT_QUIET_END, TEXT_LOUD_END), ("quiet", "loud"));
    assert_eq!(Verdict::HeardYou.text(), "HEARD YOU");
    assert_eq!(Verdict::TooQuiet.text(), "TOO QUIET");
    assert_eq!(done_text(3), "Recording 3 done");
}

#[test]
fn the_heard_threshold_is_60_by_default() {
    assert_eq!(MIC_HEARD_RMS, 60);
    assert_eq!(heard_rms_from_build(None), 60);
    assert_eq!(heard_rms_from_build(Some(" 80 ")), 80);
    assert_eq!(heard_rms_from_build(Some("loud")), 60);
    assert_eq!(heard_rms_from_build(Some("70000")), 60);
}

#[test]
fn verdict_below_at_and_above_the_threshold() {
    assert_eq!(verdict(0, 60), Verdict::TooQuiet);
    assert_eq!(verdict(59, 60), Verdict::TooQuiet);
    assert_eq!(verdict(60, 60), Verdict::HeardYou);
    assert_eq!(verdict(61, 60), Verdict::HeardYou);
    assert_eq!(capture(10).verdict(), Verdict::TooQuiet);
    assert_eq!(capture(180).verdict(), Verdict::HeardYou);
}

#[test]
fn the_countdown_is_5_4_3_2_1() {
    let texts: Vec<_> = countdown().map(count_text).collect();
    assert_eq!(texts, ["5", "4", "3", "2", "1"]);
    assert_eq!(RECORD_S, 5);
}

#[test]
fn seconds_left_counts_down_and_stops_at_the_end() {
    assert_eq!(countdown_at(true, 0), Some(5));
    assert_eq!(countdown_at(true, 1), Some(4));
    assert_eq!(countdown_at(true, 4), Some(1));
    assert_eq!(countdown_at(true, 5), None);
    assert_eq!(countdown_at(true, 99), None);
    assert_eq!(countdown_at(false, 0), None);
    assert_eq!(countdown_at(false, 2), None);
}

#[test]
fn the_countdown_is_on_unless_the_build_turns_it_off() {
    assert!(countdown_on(None));
    assert!(countdown_on(Some("1")));
    assert!(!countdown_on(Some(" 0 ")));
}

#[test]
fn the_level_bar_puts_the_threshold_in_the_middle() {
    let full = BAR_FILL_PX;
    assert_eq!(level_px(0, 60, full), 0);
    assert_eq!(level_px(6, 60, full), 0);
    assert_eq!(level_px(60, 60, full), full / 2);
    assert_eq!(level_px(600, 60, full), full);
    assert_eq!(level_px(30_000, 60, full), full);
    assert!(level_px(10, 60, full) < level_px(100, 60, full));
    assert_eq!(level_px(1, 0, full), full / 2);
}

#[test]
fn the_developer_line_has_all_numbers() {
    assert_eq!(
        dev_line(&capture(180)),
        "rec 2 · window rms 180 · rms 41 · peak 4660 · clipped 0 · limit 60"
    );
}

#[test]
fn bands_fit_inside_the_panel() {
    assert_eq!(CENTRE_X, i32::from(WIDTH) / 2);
    assert_eq!(i32::from(BAR_FILL_PX), BAR.w - 2 * BAR_LINE);
    for band in [COUNT_BAND_AREA, Area::FULL] {
        assert!(u32::from(band.x) + u32::from(band.w) <= u32::from(WIDTH));
        assert!(u32::from(band.y) + u32::from(band.h) <= u32::from(HEIGHT));
    }
}

#[test]
fn the_countdown_band_redraws_only_the_number() {
    let mut fb = FrameBuffer::new_boxed();
    draw(&mut fb, Screen::Recording { left: Some(5) });
    let mut band = FrameBuffer::new_boxed();
    draw(&mut band, Screen::Recording { left: Some(5) });
    draw_countdown(&mut band, 3);
    let (y0, y1) = (COUNT_BAND_AREA.y, COUNT_BAND_AREA.y + COUNT_BAND_AREA.h);
    let differs = |y: u16| (0..WIDTH).any(|x| fb.pixel(x, y) != band.pixel(x, y));
    assert!((y0..y1).any(differs));
    assert!(!(0..y0).chain(y1..HEIGHT).any(differs));
}

#[test]
fn every_screen_has_text_and_the_result_has_a_dev_line_at_the_bottom() {
    for screen in [
        Screen::Prompt,
        Screen::Recording { left: None },
        Screen::Recording { left: Some(5) },
        Screen::Sleeping,
    ] {
        assert!(ink_rows(screen).len() > 40, "a screen has a text line");
    }
    let rows = ink_rows(Screen::Result(capture(180)));
    assert!(rows.iter().any(|&y| y > HEIGHT - 100));
}
