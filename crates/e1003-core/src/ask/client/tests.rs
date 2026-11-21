use super::*;
use crate::ask::contract::ServerCode;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::ToString;
use alloc::vec;

const RANDOM: u32 = 0x1a2b_3c4d;
const ID: &str = "1a2b3c4d";
const TOKEN: &str = "invented-token-42";
const STOP: u64 = 50_000;
const TRANSCRIPT: &str = "{'v':1,'id':'1a2b3c4d','event':'transcript','question':'Ile to 2+2?'}\n";
const ANSWER: &str =
    "{'v':1,'id':'1a2b3c4d','event':'answer','answer':{'type':'text','text':'4'}}\n";

fn j(text: &str) -> Vec<u8> {
    text.replace('\'', "\"").into_bytes()
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Begin(String, Vec<(String, String)>),
    Write(Vec<u8>),
    Finish(u64),
    Read(u64),
}

/// One scripted connection. A reply comes at its time (ms); a read with an earlier deadline
/// times out.
#[derive(Debug, Clone)]
struct Conn {
    begin_fails: bool,
    write_fails: Option<usize>,
    status: Result<u16, Net>,
    replies: VecDeque<(u64, Result<Vec<u8>, Net>)>,
}

fn conn(replies: Vec<(u64, Result<Vec<u8>, Net>)>) -> Conn {
    Conn {
        begin_fails: false,
        write_fails: None,
        status: Ok(200),
        replies: replies.into(),
    }
}

fn ok(at: u64, text: &str) -> (u64, Result<Vec<u8>, Net>) {
    (STOP + at, Ok(j(text)))
}

fn fail(at: u64) -> (u64, Result<Vec<u8>, Net>) {
    (STOP + at, Err(Net::Failed))
}

/// The fake transport: records each call with the test step, and plays the connections.
#[derive(Debug, Default)]
struct Fake {
    now: u64,
    step: u32,
    ops: Vec<(u32, Op)>,
    conns: VecDeque<Conn>,
    current: Option<Conn>,
    writes: usize,
}

impl Fake {
    fn new(conns: Vec<Conn>) -> Self {
        Self {
            conns: conns.into(),
            ..Self::default()
        }
    }

    fn record(&mut self, op: Op) {
        self.ops.push((self.step, op));
    }

    fn begins(&self) -> Vec<&Op> {
        let begins = self.ops.iter().map(|(_, op)| op);
        begins.filter(|op| matches!(op, Op::Begin(..))).collect()
    }

    /// The data chunks of each connection.
    fn bodies(&self) -> Vec<Vec<Vec<u8>>> {
        let mut out: Vec<Vec<Vec<u8>>> = Vec::new();
        for (_, op) in &self.ops {
            match op {
                Op::Begin(..) => out.push(Vec::new()),
                Op::Write(b) => out.last_mut().unwrap().push(b.clone()),
                _ => {}
            }
        }
        out
    }
}

impl AskTransport for Fake {
    fn begin(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<(), Net> {
        let headers = headers.iter().map(|(k, v)| (k.to_string(), v.to_string()));
        self.record(Op::Begin(url.into(), headers.collect()));
        self.writes = 0;
        self.current = self.conns.pop_front();
        match &self.current {
            Some(c) if !c.begin_fails => Ok(()),
            _ => Err(Net::Failed),
        }
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), Net> {
        self.record(Op::Write(chunk.to_vec()));
        self.writes += 1;
        let c = self.current.as_ref().unwrap();
        if c.write_fails == Some(self.writes) {
            return Err(Net::Failed);
        }
        Ok(())
    }

    fn finish(&mut self, deadline_ms: u64) -> Result<u16, Net> {
        self.record(Op::Finish(deadline_ms));
        self.current.as_ref().unwrap().status
    }

    fn read(&mut self, buf: &mut [u8], deadline_ms: u64) -> Result<usize, Net> {
        self.record(Op::Read(deadline_ms));
        let c = self.current.as_mut().unwrap();
        let Some((at, reply)) = c.replies.pop_front() else {
            return Ok(0);
        };
        if at > deadline_ms {
            c.replies.push_front((at, reply));
            self.now = self.now.max(deadline_ms);
            return Err(Net::Timeout);
        }
        self.now = self.now.max(at);
        let mut bytes = reply?;
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        if n < bytes.len() {
            c.replies.push_front((at, Ok(bytes.split_off(n))));
        }
        Ok(n)
    }

    fn now_ms(&self) -> u64 {
        self.now
    }
}

fn pcm(n: usize) -> Vec<i16> {
    (0..n)
        .map(|i| i16::try_from(i % 3000).unwrap() - 1500)
        .collect()
}

fn le(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

fn upload() -> Upload {
    Upload::new(Request::new("http://invented.example:8080/", TOKEN, RANDOM))
}

/// Records 5000 samples while the stream is up (step 1), then stops (step 2).
fn ask(fake: &mut Fake) -> (Stream<'static>, Vec<i16>) {
    let samples = pcm(5000);
    let mut up = upload();
    fake.step = 1;
    up.send(fake, &samples[..1000]);
    up.send(fake, &samples[..3000]);
    up.send(fake, &samples[..4500]);
    fake.step = 2;
    fake.now = STOP;
    let leaked: &'static [i16] = Box::leak(samples.clone().into_boxed_slice());
    (up.stop(fake, leaked, STOP), samples)
}

fn events(fake: &mut Fake, stream: &mut Stream<'_>) -> Vec<Result<Event, ClientError>> {
    let mut out = Vec::new();
    loop {
        let next = stream.next(fake);
        let last = !matches!(next, Ok(Event::Transcript { .. }));
        out.push(next);
        if last {
            return out;
        }
    }
}

fn transcript() -> Event {
    Event::Transcript {
        question: "Ile to 2+2?".into(),
    }
}

#[test]
fn request_has_the_contract_headers() {
    let mut fake = Fake::new(vec![conn(vec![])]);
    upload().send(&mut fake, &pcm(10));
    let Op::Begin(url, headers) = &fake.ops[0].1 else {
        panic!("no begin")
    };
    assert_eq!(url, "http://invented.example:8080/ask");
    let want = [
        ("Authorization", "Bearer invented-token-42"),
        ("Content-Type", "application/octet-stream"),
        ("X-Ask-Contract", "1"),
        ("X-Ask-Audio", "pcm_s16le;rate=16000;channels=1"),
        ("X-Ask-Id", ID),
        ("X-Ask-Lang", "pl"),
        ("Transfer-Encoding", "chunked"),
    ];
    let want: Vec<_> = want
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    assert_eq!(headers, &want);
}

#[test]
fn chunks_go_up_while_recording_and_the_marker_with_the_last_chunk() {
    let mut fake = Fake::new(vec![conn(vec![])]);
    let (_, samples) = ask(&mut fake);
    let ops = |step| -> Vec<_> { fake.ops.iter().filter(|(s, _)| *s == step).collect() };
    let want = [
        Op::Write(le(&samples[..2048])),
        Op::Write(le(&samples[2048..4096])),
    ];
    assert!(matches!(ops(1)[0].1, Op::Begin(..)) && ops(1)[1..].iter().map(|o| &o.1).eq(&want));
    let want = [Op::Write(le(&samples[4096..])), Op::Finish(STOP + 10_000)];
    assert!(
        ops(2).iter().map(|o| &o.1).eq(&want),
        "no wait and no read before the marker"
    );
}

#[test]
fn stop_on_a_chunk_end_sends_no_empty_chunk() {
    let mut fake = Fake::new(vec![conn(vec![])]);
    let samples = pcm(4096);
    let stream = upload().stop(&mut fake, &samples, STOP);
    let ops: Vec<_> = fake.ops.iter().map(|(_, o)| o).skip(1).collect();
    let want = [
        &Op::Write(le(&samples[..2048])),
        &Op::Write(le(&samples[2048..])),
        &Op::Finish(STOP + 10_000),
    ];
    assert_eq!(ops, want);
    assert_eq!(
        stream.log_line(),
        "ask upload id=1a2b3c4d bytes=8192 retry=0"
    );
}

#[test]
fn transcript_then_answer_with_two_deadlines() {
    let mut fake = Fake::new(vec![conn(vec![ok(900, TRANSCRIPT), ok(4000, ANSWER)])]);
    let (mut stream, _) = ask(&mut fake);
    let got = events(&mut fake, &mut stream);
    assert_eq!(got[0], Ok(transcript()));
    assert!(matches!(got[1], Ok(Event::Answer { .. })));
    let reads = fake.ops.iter().filter_map(|(_, o)| match o {
        Op::Read(d) => Some(*d - STOP),
        _ => None,
    });
    assert_eq!(reads.collect::<Vec<_>>(), [10_000, 20_000]);
    let ops = fake.ops.len();
    let after = Err(ClientError::Ask(AskError::Order(Order::AfterLast)));
    assert_eq!(stream.next(&mut fake), after);
    assert_eq!(fake.ops.len(), ops, "no read after the last event");
}

#[test]
fn split_and_joined_lines_give_the_same_events() {
    let both = [TRANSCRIPT, ANSWER].concat();
    let mut fake = Fake::new(vec![conn(vec![ok(10, &both[..7]), ok(20, &both[7..])])]);
    let (mut stream, _) = ask(&mut fake);
    let got = events(&mut fake, &mut stream);
    assert_eq!(got.len(), 2);
    assert!(matches!(got[1], Ok(Event::Answer { .. })));
}

#[test]
fn no_transcript_in_10_s_is_a_timeout() {
    let mut fake = Fake::new(vec![conn(vec![ok(10_001, TRANSCRIPT)])]);
    let (mut stream, _) = ask(&mut fake);
    assert_eq!(stream.next(&mut fake), Err(ClientError::TranscriptTimeout));
    assert_eq!(stream.next(&mut fake), Err(ClientError::TranscriptTimeout));
    assert_eq!(
        ClientError::TranscriptTimeout.screen(),
        ErrorScreen::ServerError
    );
    assert_eq!(fake.begins().len(), 1, "no retry after a timeout");
}

#[test]
fn no_answer_in_20_s_is_a_timeout() {
    let mut fake = Fake::new(vec![conn(vec![ok(9_000, TRANSCRIPT), ok(20_001, ANSWER)])]);
    let (mut stream, _) = ask(&mut fake);
    let got = events(&mut fake, &mut stream);
    assert_eq!(got, [Ok(transcript()), Err(ClientError::AnswerTimeout)]);
    assert_eq!(
        ClientError::AnswerTimeout.screen(),
        ErrorScreen::ServerError
    );
}

#[test]
fn failure_before_the_transcript_sends_the_full_buffer_again() {
    let second = conn(vec![ok(3000, TRANSCRIPT), ok(5000, ANSWER)]);
    let mut fake = Fake::new(vec![conn(vec![fail(500)]), second]);
    let (mut stream, samples) = ask(&mut fake);
    let got = events(&mut fake, &mut stream);
    assert_eq!(got[0], Ok(transcript()));
    assert!(matches!(got[1], Ok(Event::Answer { .. })));
    let bodies = fake.bodies();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[1].concat(), le(&samples));
    assert!(bodies[1].iter().take(2).all(|c| c.len() == CHUNK_BYTES));
    assert_eq!(fake.begins()[0], fake.begins()[1], "same request and id");
    assert_eq!(
        stream.log_line(),
        "ask upload id=1a2b3c4d bytes=20000 retry=1"
    );
}

#[test]
fn broken_upload_while_recording_retries_at_the_stop() {
    let first = Conn {
        write_fails: Some(1),
        ..conn(vec![])
    };
    let mut fake = Fake::new(vec![
        first,
        conn(vec![ok(100, TRANSCRIPT), ok(200, ANSWER)]),
    ]);
    let (mut stream, samples) = ask(&mut fake);
    let bodies = fake.bodies();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0].len(), 1, "no write after the failure");
    assert_eq!(bodies[1].concat(), le(&samples));
    assert_eq!(events(&mut fake, &mut stream).len(), 2);
}

#[test]
fn failed_begin_and_failed_finish_are_retried() {
    let begin = Conn {
        begin_fails: true,
        ..conn(vec![])
    };
    let finish = Conn {
        status: Err(Net::Failed),
        ..conn(vec![])
    };
    for first in [begin, finish] {
        let mut fake = Fake::new(vec![first, conn(vec![ok(1, TRANSCRIPT)])]);
        let (mut stream, _) = ask(&mut fake);
        assert_eq!(stream.next(&mut fake), Ok(transcript()));
        assert_eq!(fake.begins().len(), 2);
    }
}

#[test]
fn only_one_retry() {
    let mut fake = Fake::new(vec![conn(vec![fail(100)]), conn(vec![fail(200)])]);
    let (mut stream, _) = ask(&mut fake);
    assert_eq!(stream.next(&mut fake), Err(ClientError::Connection));
    assert_eq!(fake.begins().len(), 2);
    let mut fake = Fake::new(vec![]);
    let (mut stream, _) = ask(&mut fake);
    assert_eq!(stream.next(&mut fake), Err(ClientError::Connection));
}

#[test]
fn no_retry_after_the_transcript_or_without_time() {
    let mut fake = Fake::new(vec![
        conn(vec![ok(100, TRANSCRIPT), fail(200)]),
        conn(vec![]),
    ]);
    let (mut stream, _) = ask(&mut fake);
    let got = events(&mut fake, &mut stream);
    assert_eq!(got, [Ok(transcript()), Err(ClientError::Connection)]);
    let mut fake = Fake::new(vec![conn(vec![fail(10_000)]), conn(vec![])]);
    let (mut stream, _) = ask(&mut fake);
    assert_eq!(stream.next(&mut fake), Err(ClientError::Connection));
    assert_eq!(fake.begins().len(), 1);
}

const CODES: [(&str, ServerCode); 8] = [
    ("no_speech", ServerCode::NoSpeech),
    ("bad_audio", ServerCode::BadAudio),
    ("unauthorized", ServerCode::Unauthorized),
    ("too_long", ServerCode::TooLong),
    ("busy", ServerCode::Busy),
    ("stt_failed", ServerCode::SttFailed),
    ("answer_failed", ServerCode::AnswerFailed),
    ("invented_code", ServerCode::Other),
];

#[test]
fn every_error_code_as_an_event() {
    for (code, want) in CODES {
        let line = format!("{{'v':1,'id':'{ID}','event':'error','error':'{code}'}}\n");
        let mut fake = Fake::new(vec![conn(vec![ok(100, &line)])]);
        let (mut stream, _) = ask(&mut fake);
        assert_eq!(stream.next(&mut fake), Ok(Event::Error(want)), "{code}");
    }
}

#[test]
fn every_error_code_as_a_status() {
    for (status, (code, want)) in [400, 401, 413, 503, 502, 502, 500, 422]
        .into_iter()
        .zip(CODES)
    {
        let body = format!("{{'v':1,'id':'{ID}','error':'{code}'}}");
        let c = Conn {
            status: Ok(status),
            ..conn(vec![ok(10, &body[..9]), ok(20, &body[9..])])
        };
        let mut fake = Fake::new(vec![c]);
        let (mut stream, _) = ask(&mut fake);
        let got = stream.next(&mut fake);
        assert_eq!(got, Err(ClientError::Ask(AskError::Server(want))), "{code}");
        assert_eq!(got.unwrap_err().screen(), AskError::Server(want).screen());
    }
}

#[test]
fn status_without_a_valid_body_is_a_status_error() {
    let bodies = [
        vec![],
        vec![ok(1, "not json")],
        vec![ok(1, &"x".repeat(2000))],
    ];
    for replies in bodies {
        let c = Conn {
            status: Ok(500),
            ..conn(replies)
        };
        let mut fake = Fake::new(vec![c]);
        let (mut stream, _) = ask(&mut fake);
        assert_eq!(
            stream.next(&mut fake),
            Err(ClientError::Ask(AskError::Status(500)))
        );
        assert_eq!(fake.begins().len(), 1, "no retry");
    }
}

#[test]
fn cut_and_bad_streams_are_errors() {
    let mut fake = Fake::new(vec![conn(vec![ok(100, TRANSCRIPT)]), conn(vec![])]);
    let (mut stream, _) = ask(&mut fake);
    let cut = Err(ClientError::Ask(AskError::Order(Order::EndedEarly)));
    assert_eq!(events(&mut fake, &mut stream), [Ok(transcript()), cut]);
    let mut fake = Fake::new(vec![conn(vec![ok(100, "{\n")])]);
    let (mut stream, _) = ask(&mut fake);
    assert_eq!(
        stream.next(&mut fake),
        Err(ClientError::Ask(AskError::Json))
    );
}

#[test]
fn body_stops_at_60_s_of_audio() {
    let mut fake = Fake::new(vec![conn(vec![])]);
    let samples = vec![1i16; MAX_BODY / 2 + 3000];
    let stream = upload().stop(&mut fake, &samples, STOP);
    let body = &fake.bodies()[0];
    assert_eq!(body.iter().map(Vec::len).sum::<usize>(), MAX_BODY);
    assert!(stream.log_line().ends_with("bytes=1920000 retry=0"));
}

#[test]
fn id_url_and_token_rules() {
    assert_eq!(ask_id(0xab), "000000ab");
    assert_eq!(ask_id(u32::MAX), "ffffffff");
    assert_eq!(
        ask_url("http://invented.example"),
        "http://invented.example/ask"
    );
    assert!(token_ok("a") && token_ok(&"t".repeat(MAX_TOKEN)));
    assert!(!token_ok("") && !token_ok(&"t".repeat(MAX_TOKEN + 1)));
    assert!(!token_ok("two words") && !token_ok("ząb"));
}

#[test]
fn logs_never_show_the_token() {
    let mut fake = Fake::new(vec![conn(vec![fail(1)])]);
    let request = Request::new("http://invented.example", TOKEN, RANDOM);
    assert_eq!(request.id(), ID);
    let up = Upload::new(request.clone());
    let mut texts = vec![format!("{request:?}"), format!("{up:?}")];
    let samples = pcm(10);
    let mut stream = up.stop(&mut fake, &samples, STOP);
    let errors = [
        stream.next(&mut fake).unwrap_err(),
        ClientError::TranscriptTimeout,
        ClientError::AnswerTimeout,
        ClientError::Ask(AskError::Status(401)),
    ];
    texts.extend(errors.iter().map(ToString::to_string));
    texts.extend([format!("{stream:?}"), stream.log_line()]);
    for text in texts {
        assert!(
            !text.contains(TOKEN) && !text.contains("invented.example"),
            "{text}"
        );
    }
}

#[test]
fn debug_of_the_stream_shows_no_audio_and_no_question() {
    let both = [TRANSCRIPT, ANSWER].concat();
    let mut fake = Fake::new(vec![conn(vec![ok(10, &both)])]);
    let (mut stream, samples) = ask(&mut fake);
    assert_eq!(stream.next(&mut fake), Ok(transcript()));
    let text = format!("{stream:?}");
    assert!(!text.contains(&samples[0].to_string()), "{text}");
    assert!(
        !text.contains("'text'") && !text.contains("\"4\""),
        "{text}"
    );
    assert!(text.contains(ID), "{text}");
}
