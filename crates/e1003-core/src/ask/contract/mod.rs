//! Ask contract v1: the streamed `POST /ask` response (PRD voice-ask section 10; ADR 0010
//! decisions 4 and 6). Pure code: the HTTP client gives the body bytes as values.
//!
//! The body is NDJSON: one JSON object on each line, each line ends with `\n` and has at most
//! [`MAX_LINE`] bytes. Unknown fields are ignored. [`EventParser`] takes the bytes in any split
//! and gives the events in order: `transcript`, then `answer` or `error` (an `error` can also
//! come first). Any other order is an [`AskError::Order`] error. After an error, drop the parser.
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use serde::Deserialize;
use serde_json::Value;

mod answer;

pub use answer::{
    Answer, CANVAS, ChartKind, Drawing, Geometry, Grey, MAX_POINTS, MAX_SHAPES, Point, Shape,
};

#[cfg(test)]
mod tests;

/// Most bytes in one line, without the `\n`.
pub const MAX_LINE: usize = 16_384;
/// The newest contract version that this firmware reads.
pub const SUPPORTED_VERSION: u32 = 1;
/// Most characters in a question.
pub const MAX_QUESTION_CHARS: usize = 120;

/// The answer style that the server decides (VA-D9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// The fail-safe style. A missing or unknown value is child-safe.
    ChildSafe,
    /// Only for one sure match of an enrolled adult.
    Regular,
}

/// One event of the response.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The recognised question, 1-120 characters.
    Transcript { question: String },
    /// The last event. A `question` (1-120 characters) replaces the transcript in the header.
    Answer {
        style: Style,
        question: Option<String>,
        answer: Answer,
    },
    /// A server error. This is the last event.
    Error(ServerCode),
}

/// An error code from the server (an `error` event or the status-code form).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerCode {
    NoSpeech,
    BadAudio,
    Unauthorized,
    TooLong,
    Busy,
    SttFailed,
    AnswerFailed,
    /// Any other code, or no code.
    Other,
}

impl ServerCode {
    /// Parses a code. An unknown code gives [`ServerCode::Other`].
    #[must_use]
    pub fn parse(code: &str) -> Self {
        match code {
            "no_speech" => Self::NoSpeech,
            "bad_audio" => Self::BadAudio,
            "unauthorized" => Self::Unauthorized,
            "too_long" => Self::TooLong,
            "busy" => Self::Busy,
            "stt_failed" => Self::SttFailed,
            "answer_failed" => Self::AnswerFailed,
            _ => Self::Other,
        }
    }
}

/// The error card that the device shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorScreen {
    /// The "no speech" card.
    NoSpeech,
    /// The "server error" card.
    ServerError,
}

/// A field that is missing, has a value that is not known, or is outside its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Event,
    Question,
    Answer,
    Number,
    Chart,
    Picture,
    Drawing,
    Text,
}

/// An order error of the events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// An `answer` event before the `transcript` event.
    AnswerBeforeTranscript,
    /// A second `transcript` event.
    SecondTranscript,
    /// A line after the last event.
    AfterLast,
    /// The body ends before the last event.
    EndedEarly,
}

/// Why an ask failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskError {
    /// The server sent this error code.
    Server(ServerCode),
    /// An HTTP status 4xx or 5xx without a valid error body.
    Status(u16),
    /// A line has more than [`MAX_LINE`] bytes.
    LineTooLong,
    /// A line is not a JSON object of the contract shape.
    Json,
    /// `v` is larger than [`SUPPORTED_VERSION`].
    Version(u32),
    /// `id` is not the request id.
    IdMismatch,
    /// A field is not valid.
    Invalid(Field),
    /// The events are not in the contract order.
    Order(Order),
}

impl AskError {
    /// The error card for this error: `no_speech` gives the no-speech card, all others the
    /// server error card.
    #[must_use]
    pub fn screen(self) -> ErrorScreen {
        if self == Self::Server(ServerCode::NoSpeech) {
            ErrorScreen::NoSpeech
        } else {
            ErrorScreen::ServerError
        }
    }
}

impl From<ServerCode> for AskError {
    fn from(code: ServerCode) -> Self {
        Self::Server(code)
    }
}

impl fmt::Display for AskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ask error: {self:?}")
    }
}

impl core::error::Error for AskError {}

/// The JSON shape of one line (and of the status-code error body).
#[derive(Deserialize)]
struct RawLine {
    /// A missing `v` reads as 0; only a value over [`SUPPORTED_VERSION`] is an error.
    #[serde(default)]
    v: u32,
    #[serde(default)]
    id: String,
    #[serde(default)]
    event: String,
    question: Option<String>,
    style: Option<Value>,
    answer: Option<Value>,
    error: Option<String>,
}

impl RawLine {
    fn parse(line: &[u8], id: &str) -> Result<Self, AskError> {
        let raw: Self = serde_json::from_slice(line).map_err(|_| AskError::Json)?;
        if raw.v > SUPPORTED_VERSION {
            return Err(AskError::Version(raw.v));
        }
        if raw.id == id {
            Ok(raw)
        } else {
            Err(AskError::IdMismatch)
        }
    }

    fn event(self) -> Result<Event, AskError> {
        match self.event.as_str() {
            "transcript" => {
                let question =
                    question(self.question)?.ok_or(AskError::Invalid(Field::Question))?;
                Ok(Event::Transcript { question })
            }
            "answer" => self.answer(),
            "error" => Ok(Event::Error(ServerCode::parse(
                self.error.as_deref().unwrap_or(""),
            ))),
            _ => Err(AskError::Invalid(Field::Event)),
        }
    }

    fn answer(self) -> Result<Event, AskError> {
        let style = match self.style.as_ref().and_then(Value::as_str) {
            Some("regular") => Style::Regular,
            _ => Style::ChildSafe,
        };
        let question = question(self.question)?;
        let value = self.answer.ok_or(AskError::Invalid(Field::Answer))?;
        Ok(Event::Answer {
            style,
            question,
            answer: answer::parse(value)?,
        })
    }
}

/// A present question must have 1 to [`MAX_QUESTION_CHARS`] characters.
fn question(question: Option<String>) -> Result<Option<String>, AskError> {
    match question {
        Some(q) if !answer::chars(&q, 1, MAX_QUESTION_CHARS) => {
            Err(AskError::Invalid(Field::Question))
        }
        other => Ok(other),
    }
}

/// The error of an HTTP status 4xx or 5xx (the status-code form). A body
/// `{"v":1,"id":"...","error":"<code>"}` with the request id gives [`AskError::Server`]; any other
/// body gives [`AskError::Status`].
#[must_use]
pub fn status_error(status: u16, body: &[u8], id: &str) -> AskError {
    match RawLine::parse(body, id).map(|raw| raw.error) {
        Ok(Some(code)) => AskError::Server(ServerCode::parse(&code)),
        _ => AskError::Status(status),
    }
}

/// Where the stream is in the event order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Start,
    Question,
    Done,
}

impl Stage {
    fn next(self, event: &Event) -> Result<Self, AskError> {
        match (self, event) {
            (Self::Start, Event::Transcript { .. }) => Ok(Self::Question),
            (Self::Start, Event::Answer { .. }) => {
                Err(AskError::Order(Order::AnswerBeforeTranscript))
            }
            (_, Event::Transcript { .. }) => Err(AskError::Order(Order::SecondTranscript)),
            _ => Ok(Self::Done),
        }
    }
}

/// The NDJSON line parser of one ask response.
#[derive(Debug, Clone)]
pub struct EventParser {
    id: String,
    line: Vec<u8>,
    stage: Stage,
}

impl EventParser {
    /// A parser for the request with this `X-Ask-Id`.
    #[must_use]
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            line: Vec::new(),
            stage: Stage::Start,
        }
    }

    /// Takes the next bytes of the body and gives the events of the lines that they complete.
    ///
    /// # Errors
    /// A line that is too long, not valid, or out of order.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<Event>, AskError> {
        bytes
            .split_inclusive(|&b| b == b'\n')
            .filter_map(|part| self.take(part).transpose())
            .collect()
    }

    /// Adds one part: a full line with its `\n`, or the start of a line. A full line gives its
    /// event.
    fn take(&mut self, part: &[u8]) -> Result<Option<Event>, AskError> {
        if self.stage == Stage::Done {
            return Err(AskError::Order(Order::AfterLast));
        }
        let full = part.strip_suffix(b"\n");
        let body = full.unwrap_or(part);
        if self.line.len() + body.len() > MAX_LINE {
            return Err(AskError::LineTooLong);
        }
        self.line.extend_from_slice(body);
        full.map(|_| self.accept()).transpose()
    }

    fn accept(&mut self) -> Result<Event, AskError> {
        let line = core::mem::take(&mut self.line);
        let event = RawLine::parse(&line, &self.id)?.event()?;
        self.stage = self.stage.next(&event)?;
        Ok(event)
    }

    /// Call it at the end of the body.
    ///
    /// # Errors
    /// [`Order::EndedEarly`] when the last event did not come.
    pub fn finish(&self) -> Result<(), AskError> {
        if self.stage == Stage::Done {
            Ok(())
        } else {
            Err(AskError::Order(Order::EndedEarly))
        }
    }
}

/// Parses a full body (fixtures, the simulator, the fake server).
///
/// # Errors
/// As [`EventParser::push`] and [`EventParser::finish`].
pub fn parse_body(body: &[u8], id: &str) -> Result<Vec<Event>, AskError> {
    let mut parser = EventParser::new(id);
    let events = parser.push(body)?;
    parser.finish().map(|()| events)
}
