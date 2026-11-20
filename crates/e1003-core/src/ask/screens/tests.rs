use alloc::boxed::Box;
use alloc::vec::Vec;

use embedded_graphics_core::pixelcolor::GrayColor;

use super::*;
use crate::ask::contract::ErrorScreen;
use crate::ask::session::{Phase, State};
use crate::framebuffer::FrameBuffer;

type Frame = FrameBuffer<Box<[u8]>>;

const CARDS: [Card; 5] = [
    Card::Wait,
    Card::Speech,
    Card::Thinking,
    Card::NoSpeech,
    Card::ServerError,
];

/// An invented question with Polish letters; too long for one line.
const LONG: &str = "Dlaczego żółwie morskie wracają na tę samą plażę, żeby złożyć jaja w piasku?";
/// An invented short question with Polish letters.
const SHORT: &str = "Ile nóg ma pająk?";

fn luma(fb: &Frame, x: u16, y: u16) -> Option<u8> {
    fb.pixel(x, y).map(|p| p.luma())
}

fn grey_frame() -> Frame {
    let mut fb = FrameBuffer::new_boxed();
    let _ = fb.clear(Gray4::new(9));
    fb
}

fn card(card: Card) -> Frame {
    let mut fb = grey_frame();
    draw_card(&mut fb, card);
    fb
}

fn header(question: &str) -> Frame {
    let mut fb = grey_frame();
    draw_header(&mut fb, question);
    fb
}

/// Count of pixels with luma < 8 in the columns `x0..x1` and the rows `y0..y1`.
fn ink(fb: &Frame, (x0, x1): (u16, u16), (y0, y1): (u16, u16)) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| luma(fb, x, y).is_some_and(|l| l < 8))
        .count()
}

#[test]
fn the_card_is_800_by_900_px_at_x_536_and_y_252() {
    assert_eq!((CARD.x, CARD.y, CARD.w, CARD.h), (536, 252, 800, 900));
    assert_eq!(
        (HEADER_STRIP.y, HEADER_STRIP.w, HEADER_STRIP.h),
        (0, WIDTH, 210)
    );
}

#[test]
fn every_card_has_a_10_px_black_border_a_white_inside_and_no_pixels_outside() {
    for c in CARDS {
        let fb = card(c);
        for (x, y) in [(536, 252), (545, 700), (1335, 1151), (900, 1142)] {
            assert_eq!(luma(&fb, x, y), Some(0), "{c:?} border at {x},{y}");
        }
        for (x, y) in [(546, 262), (1325, 1141), (546, 1141)] {
            assert_eq!(luma(&fb, x, y), Some(15), "{c:?} inside at {x},{y}");
        }
        for (x, y) in [(535, 700), (1336, 700), (900, 251), (900, 1152), (0, 0)] {
            assert_eq!(luma(&fb, x, y), Some(9), "{c:?} outside at {x},{y}");
        }
    }
}

#[test]
fn every_card_has_an_icon_and_the_cards_are_different() {
    let frames: Vec<Frame> = CARDS.iter().map(|&c| card(c)).collect();
    for (c, fb) in CARDS.iter().zip(&frames) {
        assert!(ink(fb, (546, 1326), (262, 1142)) > 5000, "{c:?} icon ink");
    }
    for (i, a) in frames.iter().enumerate() {
        for b in frames.iter().skip(i + 1) {
            assert_ne!(a.bytes(), b.bytes());
        }
    }
}

#[test]
fn only_the_recording_cards_show_the_stop_hint_arrow_to_the_right_edge() {
    for c in CARDS {
        let shown = ink(&card(c), (1250, 1320), (960, 1020)) > 100;
        assert_eq!(shown, matches!(c, Card::Wait | Card::Speech), "{c:?}");
    }
}

#[test]
fn the_speech_card_has_ten_level_bars_around_the_filled_microphone() {
    let fb = card(Card::Speech);
    let dark: Vec<bool> = (546..1326)
        .map(|x| luma(&fb, x, 542).is_some_and(|l| l < 8))
        .collect();
    let runs = dark
        .chunk_by(|a, b| a == b)
        .filter(|r| r.first() == Some(&true))
        .count();
    assert_eq!(
        runs,
        10 + 1,
        "ten bars and the microphone on the middle row"
    );
}

#[test]
fn each_session_state_maps_to_its_card() {
    let error = |screen| State::ErrorCard {
        screen,
        shown_ms: 0,
    };
    let table = [
        (State::Recording(Phase::Wait), Some(Card::Wait)),
        (State::Recording(Phase::Speech), Some(Card::Speech)),
        (State::Thinking { stop_ms: 0 }, Some(Card::Thinking)),
        (
            State::ThinkingWithQuestion { stop_ms: 0 },
            Some(Card::Thinking),
        ),
        (error(ErrorScreen::NoSpeech), Some(Card::NoSpeech)),
        (error(ErrorScreen::ServerError), Some(Card::ServerError)),
        (State::Answer { shown_ms: 0 }, None),
        (State::Closed, None),
    ];
    for (state, expected) in table {
        assert_eq!(card_for(state), expected, "{state:?}");
    }
}

#[test]
fn the_header_strip_has_only_black_and_white_pixels() {
    for question in [LONG, SHORT] {
        let fb = header(question);
        for y in 0..HEADER_STRIP.h {
            for x in 0..WIDTH {
                let l = luma(&fb, x, y);
                assert!(matches!(l, Some(0 | 15)), "pixel {x},{y} is {l:?}");
            }
        }
    }
}

#[test]
fn the_header_strip_has_a_10_px_rule_at_y_190_to_200_and_leaves_the_rest() {
    let fb = header(SHORT);
    for x in [0, 936, WIDTH - 1] {
        assert_eq!(luma(&fb, x, 189), Some(15), "above the rule at {x}");
        assert_eq!(luma(&fb, x, 190), Some(0), "rule top at {x}");
        assert_eq!(luma(&fb, x, 199), Some(0), "rule bottom at {x}");
        assert_eq!(luma(&fb, x, 200), Some(15), "under the rule at {x}");
    }
    assert_eq!(luma(&fb, 100, 210), Some(9));
    assert_eq!(luma(&fb, 1800, 1403), Some(9));
}

#[test]
fn a_short_question_is_shown_in_full_from_the_left_margin() {
    assert_eq!(header_line(SHORT), SHORT);
    let fb = header(SHORT);
    assert!(ink(&fb, (0, WIDTH), (0, 190)) > 1000, "question ink");
    assert_eq!(ink(&fb, (0, 40), (0, 190)), 0, "left margin is white");
    assert_eq!(
        ink(&fb, (1000, WIDTH), (0, 190)),
        0,
        "a short question ends early"
    );
}

#[test]
fn a_long_question_is_cut_to_one_line_with_an_ellipsis() {
    let line = header_line(LONG);
    assert!(line.ends_with(text::ELLIPSIS), "{line}");
    assert!(line.len() < LONG.len());
    assert!(text::measure(HEADER_FONT, &line) <= HEADER_TEXT_W);
    let fb = header(LONG);
    assert_eq!(
        ink(&fb, (WIDTH - 40, WIDTH), (0, 190)),
        0,
        "right margin is white"
    );
}

#[test]
fn the_header_font_is_dm_sans_bold_60_with_the_polish_letters() {
    let role = text::ROLES
        .iter()
        .find(|r| r.id == HEADER_FONT)
        .map(|r| (r.face, r.px));
    assert_eq!(role, Some((text::Face::SansBold, 60)));
    assert!(
        text::POLISH
            .chars()
            .all(|ch| text::has_glyph(HEADER_FONT, ch))
    );
}

#[test]
fn the_strip_threshold_makes_luma_under_8_black_and_the_rest_white() {
    for (luma, bw) in [(0, 0), (7, 0), (8, 15), (15, 15)] {
        assert_eq!(black_or_white(Gray4::new(luma)).luma(), bw, "luma {luma}");
    }
}
