//! Golden PNGs of the ask state cards and the question header strip (issue 283), of the
//! `number` answer (issue 284) and of the `chart` answer (issue 285).
use e1003_core::ask::answer::draw_answer;
use e1003_core::ask::contract::{Event, parse_body};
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

/// Draws the answer screen of an invented NDJSON body (JSON with `'` for `"`).
fn answer(question: &str, fields: &str) -> FrameBuffer<Box<[u8]>> {
    let body = format!(
        "{{'v':1,'id':'a','event':'transcript','question':'{question}'}}\n\
         {{'v':1,'id':'a','event':'answer',{fields}}}\n"
    );
    let events = parse_body(body.replace('\'', "\"").as_bytes(), "a").unwrap();
    let Some(Event::Answer { style, answer, .. }) = events.last() else {
        panic!("no answer");
    };
    let mut fb = FrameBuffer::new_boxed();
    draw_answer(&mut fb, *style, question, answer);
    fb
}

#[test]
fn number_with_a_drawing_child_safe_matches_the_golden_snapshot() {
    let legs = [
        (250, 250, 60, 330),
        (200, 420, 40, 520),
        (200, 600, 60, 720),
        (260, 760, 140, 900),
    ]
    .map(|(kx, ky, fx, fy)| {
        format!(
            "{{'kind':'line','points':[[450,520],[{kx},{ky}],[{fx},{fy}]],'width':22}},\
                 {{'kind':'line','points':[[550,520],[{},{ky}],[{},{fy}]],'width':22}}",
            1000 - kx,
            1000 - fx
        )
    })
    .join(",");
    let shapes = format!(
        "{legs},{{'kind':'line','points':[[500,0],[500,320]],'width':8}},\
         {{'kind':'circle','x':500,'y':620,'r':150,'fill':'dark'}},\
         {{'kind':'circle','x':500,'y':420,'r':100,'fill':'light'}},\
         {{'kind':'circle','x':465,'y':400,'r':22,'fill':'black'}},\
         {{'kind':'circle','x':535,'y':400,'r':22,'fill':'black'}},\
         {{'kind':'arc','x':500,'y':430,'r':50,'start':120,'end':240,'width':12}},\
         {{'kind':'rect','x':440,'y':560,'w':120,'h':40,'fill':'white'}},\
         {{'kind':'polygon','points':[[500,640],[560,700],[500,760],[440,700]],\
         'fill':'black','stroke':'light'}}"
    );
    // No style: the answer is child-safe (VA-D9).
    let fields = format!(
        "'answer':{{'type':'number','value':'8','unit':'nóg',\
         'caption':'Pająk ma osiem nóg i osiem oczu.','drawing':{{'shapes':[{shapes}]}}}}"
    );
    let fb = answer("Ile nóg ma pająk?", &fields);
    assert_snapshot("ask_answer_number_drawing_child_safe", &fb);
}

#[test]
fn number_without_a_drawing_regular_matches_the_golden_snapshot() {
    let fields = "'style':'regular','answer':{'type':'number','value':'366','unit':'dni',\
                  'caption':'Luty ma wtedy 29 dni.'}";
    let fb = answer("Ile dni ma rok przestępny?", fields);
    assert_snapshot("ask_answer_number_regular", &fb);
}

#[test]
fn bar_chart_with_a_highlight_regular_matches_the_golden_snapshot() {
    let fields = "'style':'regular','answer':{'type':'chart','kind':'bar',\
                  'labels':['pn','wt','śr','czw','pt','sob','nd'],\
                  'values':[2,0.5,4.25,-1,3,0,6],'unit':'cm','highlight':2,\
                  'caption':'W środę była burza.'}";
    let fb = answer("O ile podniosła się woda w rzece?", fields);
    assert_snapshot("ask_answer_chart_bar_regular", &fb);
}

#[test]
fn line_chart_child_safe_matches_the_golden_snapshot() {
    let fields = "'style':'child_safe','answer':{'type':'chart','kind':'line',\
                  'labels':['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'],\
                  'values':[-3,-2,2,8,13,16,18,18,13,8,3,-1],'unit':'°C','highlight':6}";
    let fb = answer("Jak ciepło jest w każdym miesiącu?", fields);
    assert_snapshot("ask_answer_chart_line_child_safe", &fb);
}
