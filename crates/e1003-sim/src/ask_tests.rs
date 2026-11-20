//! Golden PNGs of the ask state cards and the question header strip (issue 283).
use e1003_core::ask::screens::{Card, draw_card, draw_header};
use e1003_core::framebuffer::FrameBuffer;

use super::assert_snapshot;

/// An invented question with Polish letters, too long for one line.
const QUESTION: &str = "Dlaczego żółwie morskie wracają na tę samą plażę, żeby złożyć jaja?";

fn card(card: Card) -> FrameBuffer<Box<[u8]>> {
    let mut fb = FrameBuffer::new_boxed();
    draw_card(&mut fb, card);
    fb
}

#[test]
fn the_five_cards_match_their_golden_snapshots() {
    for (name, c) in [
        ("ask_card_wait", Card::Wait),
        ("ask_card_speech", Card::Speech),
        ("ask_card_thinking", Card::Thinking),
        ("ask_card_no_speech", Card::NoSpeech),
        ("ask_card_server_error", Card::ServerError),
    ] {
        assert_snapshot(name, &card(c));
    }
}

#[test]
fn thinking_with_the_question_matches_the_golden_snapshot() {
    let mut fb = card(Card::Thinking);
    draw_header(&mut fb, QUESTION);
    assert_snapshot("ask_thinking_with_question", &fb);
}
