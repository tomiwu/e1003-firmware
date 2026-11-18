use super::*;
use alloc::format;
use alloc::string::ToString;
use alloc::vec;
use proptest::prelude::*;

const ID: &str = "1a2b3c4d";

macro_rules! fx {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/ask/",
            $name,
            ".ndjson"
        ))
        .as_slice()
    };
}

/// JSON with `'` in place of `"`, so the test strings stay short.
fn j(text: &str) -> String {
    text.replace('\'', "\"")
}

fn parse(body: &[u8]) -> Result<Vec<Event>, AskError> {
    parse_body(body, ID)
}

fn answer(body: &[u8]) -> (Style, Option<String>, Answer) {
    match parse(body).unwrap().pop() {
        Some(Event::Answer {
            style,
            question,
            answer,
        }) => (style, question, answer),
        other => panic!("no answer: {other:?}"),
    }
}

fn invalid(field: Field) -> Result<Vec<Event>, AskError> {
    Err(AskError::Invalid(field))
}

#[test]
fn number_fixture_parses_in_order() {
    let events = parse(fx!("valid/number")).unwrap();
    let question = "Ile nóg ma pająk?".to_string();
    assert_eq!(events[0], Event::Transcript { question });
    let geometry = Geometry::Circle {
        x: 500,
        y: 300,
        r: 120,
    };
    let shapes = vec![Shape {
        geometry,
        fill: Some(Grey::Black),
        stroke: Grey::Black,
    }];
    let (value, unit, caption) = ("8".into(), String::new(), String::new());
    let number = Answer::Number {
        value,
        unit,
        drawing: Some(Drawing { shapes }),
        caption,
    };
    assert_eq!(
        answer(fx!("valid/number")),
        (Style::ChildSafe, None, number)
    );
}

#[test]
fn number_drops_a_drawing_outside_the_limits() {
    let (style, _, answer) = answer(fx!("valid/number-bad-drawing"));
    assert_eq!(style, Style::Regular);
    assert!(matches!(answer, Answer::Number { drawing: None, ref unit, .. } if unit == "nóg"));
}

#[test]
fn chart_fixture_ignores_unknown_fields() {
    let (style, _, answer) = answer(fx!("valid/chart"));
    assert_eq!(style, Style::Regular);
    let Answer::Chart {
        kind,
        labels,
        values,
        unit,
        highlight,
        ..
    } = answer
    else {
        panic!()
    };
    assert_eq!(
        (kind, highlight, unit.as_str()),
        (ChartKind::Bar, Some(2), "mm")
    );
    assert_eq!(
        (labels, values),
        (
            vec!["pn".into(), "wt".into(), "śr".into()],
            vec![2.0, 0.5, 4.0]
        )
    );
}

#[test]
fn picture_has_all_shape_kinds_and_a_missing_style_is_child_safe() {
    let (style, question, answer) = answer(fx!("valid/picture"));
    assert_eq!(style, Style::ChildSafe);
    assert_eq!(question.as_deref(), Some("Jak wygląda mały domek?"));
    let Answer::Picture { drawing, caption } = answer else {
        panic!()
    };
    let s = &drawing.shapes;
    assert_eq!(
        (caption.as_str(), s.len(), s[1].geometry.point_count()),
        ("Domek", 5, 3)
    );
    assert_eq!(
        (s[2].fill, s[3].fill, s[4].stroke),
        (Some(Grey::White), None, Grey::Dark)
    );
    assert!(matches!(s[0].geometry, Geometry::Rect { w: 600, .. }));
}

#[test]
fn text_fixture_with_an_unknown_style_is_child_safe() {
    let text = Answer::Text {
        text: "Pająk ma osiem nóg.".into(),
    };
    assert_eq!(answer(fx!("valid/text")), (Style::ChildSafe, None, text));
}

#[test]
fn error_events_end_the_stream() {
    assert_eq!(
        parse(fx!("valid/no-speech")),
        Ok(vec![Event::Error(ServerCode::NoSpeech)])
    );
    let events = parse(fx!("valid/answer-failed")).unwrap();
    assert_eq!(events[1], Event::Error(ServerCode::AnswerFailed));
}

#[test]
fn invalid_fixtures_give_their_typed_error() {
    use AskError::{IdMismatch, Invalid, Json, Order as O, Version};
    let cases: [(&[u8], AskError); 13] = [
        (
            fx!("invalid/answer-first"),
            O(Order::AnswerBeforeTranscript),
        ),
        (fx!("invalid/two-transcripts"), O(Order::SecondTranscript)),
        (fx!("invalid/after-last"), O(Order::AfterLast)),
        (fx!("invalid/cut"), O(Order::EndedEarly)),
        (fx!("invalid/cut-line"), O(Order::EndedEarly)),
        (fx!("invalid/version-2"), Version(2)),
        (fx!("invalid/wrong-id"), IdMismatch),
        (fx!("invalid/unknown-event"), Invalid(Field::Event)),
        (fx!("invalid/unknown-type"), Invalid(Field::Answer)),
        (fx!("invalid/picture-bad-drawing"), Invalid(Field::Drawing)),
        (fx!("invalid/chart-mismatch"), Invalid(Field::Chart)),
        (fx!("invalid/empty-question"), Invalid(Field::Question)),
        (fx!("invalid/not-json"), Json),
    ];
    for (body, error) in cases {
        assert_eq!(parse(body), Err(error));
    }
}

/// A transcript line and an answer line with this `answer` object.
fn with_answer(answer: &str) -> Result<Vec<Event>, AskError> {
    let head = j(&format!("{{'v':1,'id':'{ID}'"));
    let body = format!(
        "{head},{}}}\n{head},{}{answer}}}\n",
        j("'event':'transcript','question':'P?'"),
        j("'event':'answer','answer':")
    );
    parse(body.as_bytes())
}

fn picture(shapes: &str) -> Result<Vec<Event>, AskError> {
    with_answer(&j(&format!(
        "{{'type':'picture','caption':'Obraz','drawing':{{'shapes':[{shapes}]}}}}"
    )))
}

#[test]
fn drawings_outside_the_limits_are_an_error_for_picture() {
    let dot = j("{'kind':'circle','x':1,'y':1,'r':1}");
    let long_line = j(&format!(
        "{{'kind':'line','width':1,'points':[{}]}}",
        vec!["[1,1]"; MAX_POINTS].join(",")
    ));
    let outside = [
        String::new(),
        vec![dot.as_str(); MAX_SHAPES + 1].join(","),
        format!("{long_line},{dot}"),
        j("{'kind':'rect','x':500,'y':0,'w':501,'h':1}"),
        j("{'kind':'line','width':1,'points':[[1,1]]}"),
        j("{'kind':'line','width':0,'points':[[1,1],[2,2]]}"),
        j("{'kind':'polygon','points':[[1,1],[2,2]]}"),
        j("{'kind':'polygon','points':[[1,1],[2,2],[2,1001]]}"),
        j("{'kind':'arc','x':1,'y':1,'r':1,'start':0,'end':361,'width':1}"),
        j("{'kind':'arc','x':1,'y':1,'r':1,'start':0,'end':90,'width':0}"),
    ];
    for shapes in outside {
        assert_eq!(picture(&shapes), invalid(Field::Drawing), "{shapes}");
    }
    for shapes in [
        j("{'kind':'star','x':1}"),
        j("{'kind':'circle','x':1,'y':1,'r':1,'fill':'red'}"),
    ] {
        assert_eq!(picture(&shapes), invalid(Field::Answer), "{shapes}");
    }
    assert!(picture(&vec![dot.as_str(); MAX_SHAPES].join(",")).is_ok());
    assert!(picture(&long_line).is_ok());
}

#[test]
fn answer_fields_outside_the_limits_are_errors() {
    let (long, chart) = ("x".repeat(81), "'type':'chart','kind':'bar'");
    let cases = [
        (
            "{'type':'number','value':'123456789'}".into(),
            Field::Number,
        ),
        ("{'type':'number','value':''}".into(), Field::Number),
        (
            "{'type':'number','value':'1','unit':'123456789'}".into(),
            Field::Number,
        ),
        (
            format!("{{'type':'number','value':'1','caption':'{long}'}}"),
            Field::Number,
        ),
        ("{'type':'text','text':''}".into(), Field::Text),
        (
            format!("{{'type':'text','text':'{}'}}", "ą".repeat(201)),
            Field::Text,
        ),
        (
            format!("{{{chart},'labels':['a'],'values':[1]}}"),
            Field::Chart,
        ),
        (
            format!("{{{chart},'labels':['a','abcde'],'values':[1,2]}}"),
            Field::Chart,
        ),
        (
            format!("{{{chart},'labels':['a','b'],'values':[1,2],'highlight':2}}"),
            Field::Chart,
        ),
        (
            format!("{{{chart},'labels':['a','b'],'values':[1,2],'unit':'{long}'}}"),
            Field::Chart,
        ),
        (
            "{'type':'chart','kind':'pie','labels':['a','b'],'values':[1,2]}".into(),
            Field::Answer,
        ),
        (
            "{'type':'picture','caption':'','drawing':{'shapes':[]}}".into(),
            Field::Picture,
        ),
        (
            "{'type':'picture','caption':'a\\nb','drawing':{'shapes':[]}}".into(),
            Field::Picture,
        ),
        ("7".into(), Field::Answer),
    ];
    for (answer, field) in cases {
        assert_eq!(with_answer(&j(&answer)), invalid(field), "{answer}");
    }
    let no_answer = j(&format!(
        "{{'v':1,'id':'{ID}','event':'transcript','question':'P?'}}\n{{'v':1,'id':'{ID}','event':'answer'}}\n"
    ));
    assert_eq!(parse(no_answer.as_bytes()), invalid(Field::Answer));
    let question = j(&format!(
        "{{'v':1,'id':'{ID}','event':'transcript','question':'{}'}}\n",
        "q".repeat(121)
    ));
    assert_eq!(parse(question.as_bytes()), invalid(Field::Question));
}

#[test]
fn a_line_over_the_limit_is_an_error() {
    let mut line = j(&format!(
        "{{'v':1,'id':'{ID}','event':'error','error':'busy'}}"
    ))
    .into_bytes();
    line.resize(MAX_LINE, b' ');
    line.push(b'\n');
    assert_eq!(parse(&line), Ok(vec![Event::Error(ServerCode::Busy)]));
    let mut parser = EventParser::new(ID);
    assert_eq!(parser.push(&line[..MAX_LINE]), Ok(vec![]));
    assert_eq!(parser.push(b" "), Err(AskError::LineTooLong));
}

#[test]
fn error_codes_map_to_ask_errors_and_screens() {
    use ServerCode::{
        AnswerFailed, BadAudio, Busy, NoSpeech, Other, SttFailed, TooLong, Unauthorized,
    };
    let codes = [
        ("bad_audio", BadAudio),
        ("unauthorized", Unauthorized),
        ("too_long", TooLong),
        ("busy", Busy),
        ("stt_failed", SttFailed),
        ("answer_failed", AnswerFailed),
        ("something_new", Other),
        ("no_speech", NoSpeech),
    ];
    for (text, code) in codes {
        let screen = if code == NoSpeech {
            ErrorScreen::NoSpeech
        } else {
            ErrorScreen::ServerError
        };
        assert_eq!(
            (ServerCode::parse(text), AskError::from(code).screen()),
            (code, screen)
        );
        let body = j(&format!("{{'v':1,'id':'{ID}','error':'{text}'}}"));
        assert_eq!(
            status_error(400, body.as_bytes(), ID),
            AskError::Server(code)
        );
    }
    let missing = j(&format!("{{'v':1,'id':'{ID}','event':'error'}}\n"));
    assert_eq!(parse(missing.as_bytes()), Ok(vec![Event::Error(Other)]));
    let no_version = j(&format!("{{'id':'{ID}','event':'error','error':'busy'}}\n"));
    assert_eq!(parse(no_version.as_bytes()), Ok(vec![Event::Error(Busy)]));
}

#[test]
fn a_status_body_that_is_not_valid_gives_the_status() {
    let bodies = [
        String::new(),
        "<html>".into(),
        j("{'v':1,'id':'00000000','error':'busy'}"),
        j(&format!("{{'v':2,'id':'{ID}','error':'busy'}}")),
        j(&format!("{{'v':1,'id':'{ID}'}}")),
    ];
    for body in bodies {
        assert_eq!(
            status_error(503, body.as_bytes(), ID),
            AskError::Status(503)
        );
    }
    assert_eq!(AskError::Status(503).screen(), ErrorScreen::ServerError);
    assert_eq!(AskError::Status(503).to_string(), "ask error: Status(503)");
}

proptest! {
    #[test]
    fn a_body_split_at_random_positions_gives_the_same_events(
        fixture in 0..5usize,
        cuts in proptest::collection::vec(any::<prop::sample::Index>(), 0..12),
    ) {
        let bodies = [
            fx!("valid/number"),
            fx!("valid/chart"),
            fx!("valid/picture"),
            fx!("valid/text"),
            fx!("valid/answer-failed"),
        ];
        let body = bodies[fixture];
        let mut points: Vec<usize> = cuts.iter().map(|i| i.index(body.len() + 1)).collect();
        points.extend([0, body.len()]);
        points.sort_unstable();
        let mut parser = EventParser::new(ID);
        let mut events = Vec::new();
        for pair in points.windows(2) {
            events.extend(parser.push(&body[pair[0]..pair[1]]).unwrap());
        }
        prop_assert_eq!(parser.finish(), Ok(()));
        prop_assert_eq!(events, parse(body).unwrap());
    }
}
