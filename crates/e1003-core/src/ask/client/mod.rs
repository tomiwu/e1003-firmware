//! The ask client: `POST /ask` with the audio while it records, and the streamed events (PRD
//! voice-ask sections 7 and 10, VA-T7, VA-T7b, VA-D13, VA-D17, VA-D18, VA-D21; ADR 0010).
//! Pure code: the firmware gives an [`AskTransport`], which also gives the time.
//!
//! While the microphone records, [`Upload::send`] sends each whole chunk of [`CHUNK_BYTES`].
//! At the stop, [`Upload::stop`] sends the rest (the last data chunk, any size) and the
//! end-of-audio marker in the same step, without a wait. [`Stream::next`] then gives the
//! events in order. When the connection fails before the `transcript` event and time is left
//! in VA-T7, the client sends the full buffer again, one time (VA-D17).

#[cfg(test)]
mod tests;

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::ask::contract::{self, AskError, ErrorScreen, Event, EventParser, Order};
use crate::ask::session::{ANSWER_TIMEOUT_MS, TRANSCRIPT_TIMEOUT_MS};

/// Bytes in each data chunk, except the last.
pub const CHUNK_BYTES: usize = 4096;
const CHUNK_SAMPLES: usize = CHUNK_BYTES / 2;
/// Most body bytes: 60 s of 16 kHz 16-bit mono PCM.
pub const MAX_BODY: usize = 1_920_000;
const MAX_SAMPLES: usize = MAX_BODY / 2;
/// Longest `ask_token`, in bytes.
pub const MAX_TOKEN: usize = 128;
/// Most bytes read of an error body (the status-code form).
const MAX_ERROR_BODY: usize = 512;
/// Bytes of one response read.
const READ_BYTES: usize = 1024;

/// A transport failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Net {
    /// The connection failed or closed with an error.
    Failed,
    /// The deadline passed.
    Timeout,
}

/// One HTTP request with a chunked body and a streamed response. The firmware uses
/// `EspHttpConnection`; tests use a fake.
pub trait AskTransport {
    /// Opens a new connection and sends `POST url` with `headers`.
    ///
    /// # Errors
    /// [`Net`] when the connection fails.
    fn begin(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<(), Net>;
    /// Sends one data chunk.
    ///
    /// # Errors
    /// [`Net`] when the connection fails.
    fn write(&mut self, chunk: &[u8]) -> Result<(), Net>;
    /// Sends the end-of-audio marker (the zero-length chunk) and reads the status line and
    /// headers. Gives the HTTP status.
    ///
    /// # Errors
    /// [`Net`] when the connection fails or `deadline_ms` passes.
    fn finish(&mut self, deadline_ms: u64) -> Result<u16, Net>;
    /// Reads the next body bytes into `buf`. 0 is the end of the body.
    ///
    /// # Errors
    /// [`Net::Timeout`] when no byte comes before `deadline_ms`; [`Net::Failed`] on a failure.
    fn read(&mut self, buf: &mut [u8], deadline_ms: u64) -> Result<usize, Net>;
    /// The time now, in ms, on the clock of the `stop_ms` of [`Upload::stop`].
    fn now_ms(&self) -> u64;
}

/// Why the ask gave no answer. The text never has the token or the URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientError {
    /// The server or the contract parser gave this error.
    Ask(AskError),
    /// The connection failed, also after the retry.
    Connection,
    /// No `transcript` event 10 s after the stop (VA-T7).
    TranscriptTimeout,
    /// No `answer` event 20 s after the stop (VA-T7b).
    AnswerTimeout,
}

impl ClientError {
    /// The error card: `no_speech` gives the no-speech card, all others the server error card.
    #[must_use]
    pub fn screen(self) -> ErrorScreen {
        match self {
            Self::Ask(e) => e.screen(),
            _ => ErrorScreen::ServerError,
        }
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ask client: {self:?}")
    }
}

impl core::error::Error for ClientError {}

/// True when `token` can be an `ask_token`: 1 to [`MAX_TOKEN`] printable ASCII bytes, no space.
#[must_use]
pub fn token_ok(token: &str) -> bool {
    (1..=MAX_TOKEN).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

/// `<server_url>/ask`. A slash at the end of `server_url` is removed.
#[must_use]
pub fn ask_url(server_url: &str) -> String {
    format!("{}/ask", server_url.trim_end_matches('/'))
}

/// The `X-Ask-Id`: 8 lower-case hex digits of a random value.
#[must_use]
pub fn ask_id(random: u32) -> String {
    format!("{random:08x}")
}

/// The request of one ask. `Debug` shows the id only (no token, no URL).
#[derive(Clone)]
pub struct Request {
    url: String,
    auth: String,
    id: String,
}

impl Request {
    /// The request to `<server_url>/ask` with the Bearer `token` and the id from `random`.
    #[must_use]
    pub fn new(server_url: &str, token: &str, random: u32) -> Self {
        Self {
            url: ask_url(server_url),
            auth: format!("Bearer {token}"),
            id: ask_id(random),
        }
    }

    /// The `X-Ask-Id`.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The headers of PRD section 10.
    fn headers(&self) -> [(&str, &str); 7] {
        [
            ("Authorization", &self.auth),
            ("Content-Type", "application/octet-stream"),
            ("X-Ask-Contract", "1"),
            ("X-Ask-Audio", "pcm_s16le;rate=16000;channels=1"),
            ("X-Ask-Id", &self.id),
            ("X-Ask-Lang", "pl"),
            ("Transfer-Encoding", "chunked"),
        ]
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Request")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// No request yet.
    Closed,
    /// The request is open; this count of samples is sent.
    Open(usize),
    /// The connection failed.
    Broken,
}

/// A failure of one connection step.
#[derive(Debug, Clone, Copy)]
enum Fail {
    Net(Net),
    Ask(AskError),
}

impl From<Net> for Fail {
    fn from(net: Net) -> Self {
        Self::Net(net)
    }
}

impl From<AskError> for Fail {
    fn from(e: AskError) -> Self {
        Self::Ask(e)
    }
}

/// The upload while the microphone records.
#[derive(Debug)]
pub struct Upload {
    request: Request,
    link: Link,
    bytes: usize,
    retried: bool,
}

impl Upload {
    /// An upload that opens the request at the first [`Upload::send`].
    #[must_use]
    pub fn new(request: Request) -> Self {
        Self {
            request,
            link: Link::Closed,
            bytes: 0,
            retried: false,
        }
    }

    /// Opens the request at the first call, then sends each whole chunk of `samples` (all
    /// samples recorded so far) that is not sent yet. After a failure it sends nothing; the
    /// stop then sends the full buffer again (VA-D17).
    pub fn send(&mut self, t: &mut impl AskTransport, samples: &[i16]) {
        let sent = self
            .start(t)
            .and_then(|from| self.write(t, samples, from, true));
        self.link = sent.map_or(Link::Broken, Link::Open);
    }

    /// The stop: sends the rest of `samples` and the end-of-audio marker at once, and reads
    /// the status. `stop_ms` (the time of the stop) starts the VA-T7 and VA-T7b timeouts.
    /// An error comes from the first [`Stream::next`].
    pub fn stop<'s>(
        self,
        t: &mut impl AskTransport,
        samples: &'s [i16],
        stop_ms: u64,
    ) -> Stream<'s> {
        let parser = EventParser::new(self.request.id());
        let mut stream = Stream {
            upload: self,
            samples,
            stop_ms,
            parser,
            queue: VecDeque::new(),
            transcript: false,
            state: Ok(()),
        };
        stream.state = stream.complete(t);
        stream
    }

    /// Opens the request when it is closed. Gives the count of samples sent.
    fn start(&self, t: &mut impl AskTransport) -> Result<usize, Net> {
        match self.link {
            Link::Closed => t
                .begin(&self.request.url, &self.request.headers())
                .map(|()| 0),
            Link::Open(sent) => Ok(sent),
            Link::Broken => Err(Net::Failed),
        }
    }

    /// Sends `samples` from `from` in chunks; with `whole`, only whole chunks. Gives the count
    /// of samples sent.
    fn write(
        &mut self,
        t: &mut impl AskTransport,
        samples: &[i16],
        from: usize,
        whole: bool,
    ) -> Result<usize, Net> {
        let all = samples.get(..MAX_SAMPLES).unwrap_or(samples);
        let rest = all.get(from..).unwrap_or_default();
        let chunks = rest.chunks(CHUNK_SAMPLES);
        let mut sent = from;
        for chunk in chunks.take_while(|c| !whole || c.len() == CHUNK_SAMPLES) {
            let bytes: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
            t.write(&bytes)?;
            sent += chunk.len();
            self.bytes += bytes.len();
        }
        Ok(sent)
    }
}

/// The response of one ask. `Debug` shows no audio and no event text.
pub struct Stream<'s> {
    upload: Upload,
    samples: &'s [i16],
    stop_ms: u64,
    parser: EventParser,
    queue: VecDeque<Event>,
    transcript: bool,
    /// An error, or the end after the last event: [`Stream::next`] gives it again.
    state: Result<(), ClientError>,
}

impl fmt::Debug for Stream<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stream")
            .field("upload", &self.upload)
            .field("transcript", &self.transcript)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl Stream<'_> {
    /// The next event: `transcript`, then `answer` or `error` (an `error` can come first).
    ///
    /// # Errors
    /// [`ClientError`]. After an error, and after the last event, every call gives an error
    /// (after the last event: [`Order::AfterLast`]) and does no I/O.
    pub fn next(&mut self, t: &mut impl AskTransport) -> Result<Event, ClientError> {
        loop {
            self.state?;
            if let Some(event) = self.queue.pop_front() {
                return Ok(self.deliver(event));
            }
            let result = self.read(t);
            self.state = self.recover(t, result);
        }
    }

    /// The log line: the id, the body bytes sent (with the retry) and the retry count.
    #[must_use]
    pub fn log_line(&self) -> String {
        let up = &self.upload;
        let retry = u8::from(up.retried);
        format!(
            "ask upload id={} bytes={} retry={retry}",
            up.request.id(),
            up.bytes
        )
    }

    fn deliver(&mut self, event: Event) -> Event {
        if matches!(event, Event::Transcript { .. }) {
            self.transcript = true;
        } else {
            self.state = Err(ClientError::Ask(AskError::Order(Order::AfterLast)));
        }
        event
    }

    fn deadline(&self) -> u64 {
        let wait = if self.transcript {
            ANSWER_TIMEOUT_MS
        } else {
            TRANSCRIPT_TIMEOUT_MS
        };
        self.stop_ms.saturating_add(wait)
    }

    /// Sends the rest and the marker, then checks the status.
    fn complete(&mut self, t: &mut impl AskTransport) -> Result<(), ClientError> {
        let result = self.try_complete(t);
        self.recover(t, result)
    }

    fn try_complete(&mut self, t: &mut impl AskTransport) -> Result<(), Fail> {
        let from = self.upload.start(t)?;
        self.upload.write(t, self.samples, from, false)?;
        match t.finish(self.deadline())? {
            200 => Ok(()),
            status => Err(Fail::Ask(self.status_error(t, status))),
        }
    }

    /// The status-code form: reads the error body until its end, the limit or the deadline.
    fn status_error(&self, t: &mut impl AskTransport, status: u16) -> AskError {
        let mut body = Vec::new();
        let mut buf = [0u8; 256];
        while body.len() <= MAX_ERROR_BODY {
            match t.read(&mut buf, self.deadline()) {
                Ok(n) if n > 0 => body.extend_from_slice(buf.get(..n).unwrap_or_default()),
                _ => break,
            }
        }
        contract::status_error(status, &body, self.upload.request.id())
    }

    /// Reads the next bytes into the parser.
    fn read(&mut self, t: &mut impl AskTransport) -> Result<(), Fail> {
        let mut buf = [0u8; READ_BYTES];
        let n = t.read(&mut buf, self.deadline())?;
        if n == 0 {
            self.parser.finish()?;
        }
        let events = self.parser.push(buf.get(..n).unwrap_or_default())?;
        self.queue.extend(events);
        Ok(())
    }

    /// A connection failure before the transcript, with time left in VA-T7 and no retry yet,
    /// sends the full buffer again (VA-D17).
    fn recover(
        &mut self,
        t: &mut impl AskTransport,
        result: Result<(), Fail>,
    ) -> Result<(), ClientError> {
        match result {
            Err(Fail::Net(Net::Failed)) if self.can_retry(t) => self.retry(t),
            other => other.map_err(|fail| self.error(fail)),
        }
    }

    fn can_retry(&self, t: &impl AskTransport) -> bool {
        let left = t.now_ms() < self.stop_ms.saturating_add(TRANSCRIPT_TIMEOUT_MS);
        left && !self.transcript && !self.upload.retried
    }

    fn error(&self, fail: Fail) -> ClientError {
        match fail {
            Fail::Net(Net::Failed) => ClientError::Connection,
            Fail::Net(Net::Timeout) if self.transcript => ClientError::AnswerTimeout,
            Fail::Net(Net::Timeout) => ClientError::TranscriptTimeout,
            Fail::Ask(e) => ClientError::Ask(e),
        }
    }

    fn retry(&mut self, t: &mut impl AskTransport) -> Result<(), ClientError> {
        self.upload.retried = true;
        self.upload.link = Link::Closed;
        self.parser = EventParser::new(self.upload.request.id());
        self.complete(t)
    }
}
