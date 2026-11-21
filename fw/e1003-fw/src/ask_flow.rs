//! One voice ask from the press to the close (PRD voice-ask sections 5, 7 and 8; ADR 0010).
//! The microphone records in its own thread from the start, and Wi-Fi starts in another
//! thread. This thread runs the VAD and the stop rule, uploads, drives `ask::session` and
//! refreshes the panel. The log gets the VA-N2c timing lines only: no text, no audio.

use std::borrow::BorrowMut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::{self, ScopedJoinHandle};
use std::time::Instant;

use e1003_core::ask::answer::draw_answer;
use e1003_core::ask::client::{Request, Stream, Upload};
use e1003_core::ask::contract::{Answer, AskError, ErrorScreen, Event, Style};
use e1003_core::ask::screens::{card_for, draw_card, draw_header};
use e1003_core::ask::session::{Input, Session, State};
use e1003_core::ask::stop_rule::{Decision, StopReason, StopRule};
use e1003_core::ask::vad::Vad;
use e1003_core::framebuffer::FrameBuffer;
use e1003_core::input::ButtonEdge;
use e1003_core::refresh_policy::{RefreshCounters, Step};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::i2s::I2S0;
use esp_idf_svc::nvs::EspDefaultNvsPartition;

use crate::ask_audio::{self, AskBuffer, Flow, Mark};
use crate::ask_http::{self, EspAsk};
use crate::mic::{Mic, MicPins};
use crate::mic_level::EnableLevel;
use crate::wifi::{self, Wifi};
use crate::{bsp, display, elapsed_ms, elapsed_t, sleep};

const MIC_STACK: usize = 8 * 1024;
const WIFI_STACK: usize = 16 * 1024;

type Pcm = (u64, Vec<u8>);

/// The parts of the ask: the microphone and the NVS settings.
pub struct Kit {
    mic: Mic,
    url: String,
    token: String,
    silence_ms: Option<u32>,
}

impl Kit {
    /// The ask parts when NVS has a valid `server_url` and `ask_token`. Else `None`, and the
    /// right button keeps its calendar action.
    pub fn new(
        nvs: Option<&EspDefaultNvsPartition>,
        i2s0: I2S0<'static>,
        pins: MicPins,
    ) -> Option<Self> {
        let Some((url, token)) = nvs.and_then(ask_http::settings) else {
            log::info!("ask: off, no valid {} in NVS", ask_http::KEY_ASK_TOKEN);
            return None;
        };
        let silence_ms = nvs.and_then(ask_http::silence_ms);
        let level = EnableLevel::from_build(option_env!("E1003_MIC_ENABLE"));
        let mic = Mic::new(i2s0, pins, level)
            .inspect_err(|e| log::error!("mic: {e}"))
            .ok()?;
        log::info!("{}", mic.level().line());
        Some(Self {
            mic,
            url,
            token,
            silence_ms,
        })
    }
}

/// The panel and the inputs of one ask.
pub struct Io<'a> {
    pub boot: Instant,
    pub panel: Option<&'a mut display::Panel>,
    pub counters: &'a mut RefreshCounters,
    pub button: Option<&'a sleep::HomeButton>,
    /// Another button or a touch: closes the answer (VA-F10).
    pub other: &'a mut dyn FnMut() -> Option<Input>,
}

/// No other input (the boot ask: touch and the other buttons are not set up yet).
pub fn no_other() -> Option<Input> {
    None
}

impl Io<'_> {
    fn draw(&mut self, step: Step, f: impl FnOnce(&mut FrameBuffer<Box<[u8]>>)) -> bool {
        let Some(panel) = self.panel.as_deref_mut() else {
            return false;
        };
        panel
            .ask_step(self.boot, self.counters, step, f)
            .inspect_err(|e| log::error!("ask screen: {e}"))
            .is_ok()
    }

    fn mark(&self, mark: Mark) {
        log::info!("{}", ask_audio::mark_line(mark, elapsed_ms(self.boot)));
    }
}

/// The texts of the screens. They never go to the log.
#[derive(Default)]
struct Shown {
    question: String,
    answer: Option<(Style, Answer)>,
}

fn show(io: &mut Io<'_>, state: State, step: Step, shown: &Shown) {
    let done = match (state, &shown.answer) {
        (State::ThinkingWithQuestion { .. }, _) => {
            io.draw(step, |fb| draw_header(fb, &shown.question))
        }
        (State::Answer { .. }, Some((style, answer))) => {
            io.draw(step, |fb| draw_answer(fb, *style, &shown.question, answer))
        }
        _ => card_for(state).is_some_and(|card| io.draw(step, |fb| draw_card(fb, card))),
    };
    match state {
        State::ThinkingWithQuestion { .. } if done => io.mark(Mark::QuestionShown),
        State::Answer { .. } if done => io.mark(Mark::AnswerShown),
        _ => {}
    }
}

fn handle(io: &mut Io<'_>, session: &mut Session, input: Input, shown: &Shown) {
    if let Some(step) = session.handle(input, elapsed_ms(io.boot)) {
        show(io, session.state(), step, shown);
    }
}

/// The VAD and the stop rule of one recording.
struct Rec {
    vad: Vad,
    rule: StopRule,
    first_ms: Option<u64>,
    press: bool,
    speech_ms: Option<u32>,
    speech_logged: bool,
}

impl Rec {
    /// Gives the samples that came from the microphone to the VAD and the stop rule. Returns
    /// the session input at the stop. A gone microphone thread is an error.
    fn drain(&mut self, rx: &Receiver<Pcm>, buf: &mut AskBuffer) -> Option<Input> {
        loop {
            let (t_ms, bytes) = match rx.try_recv() {
                Ok(pcm) => pcm,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    return Some(Input::Error(ErrorScreen::ServerError));
                }
            };
            self.first_ms.get_or_insert(t_ms);
            let (vad, rule, press, speech) = (
                &mut self.vad,
                &mut self.rule,
                &mut self.press,
                &mut self.speech_ms,
            );
            let mut decision = Decision::Continue;
            let flow = buf.push_le(&bytes, &mut |_, frame| {
                decision = vad.push(frame, std::mem::take(press), rule);
                *speech = speech.or(rule.speech_end_ms());
                if decision == Decision::Continue {
                    Flow::More
                } else {
                    Flow::Stop
                }
            });
            match decision {
                Decision::Stop {
                    reason,
                    speech_end_ms,
                } => {
                    return Some(Input::Stopped {
                        reason,
                        speech_end_ms,
                    });
                }
                Decision::Continue if flow == Flow::Stop => {
                    return Some(Input::Stopped {
                        reason: StopReason::MaxLength,
                        speech_end_ms: self.rule.speech_end_ms(),
                    });
                }
                Decision::Continue => {}
            }
        }
    }

    /// Ms since boot of the speech start, one time.
    fn speech_start(&mut self) -> Option<u64> {
        if self.speech_logged {
            return None;
        }
        let ms = ask_audio::audio_ms(self.first_ms?, self.speech_ms?);
        self.speech_logged = true;
        Some(ms)
    }
}

fn join<W>(job: &mut Option<ScopedJoinHandle<'_, Option<W>>>, io: &Io<'_>) -> Option<W> {
    let w = job.take()?.join().ok().flatten();
    if w.is_some() {
        io.mark(Mark::WifiUp);
    }
    w
}

/// Runs one ask. `up` starts Wi-Fi in its own thread while the microphone records; the
/// Wi-Fi that it gives is halted when the answer arrives and goes back to the caller. After
/// the close, the caller draws the calendar with a full GC16.
pub fn run<W: BorrowMut<Wifi> + Send>(
    kit: &mut Kit,
    io: &mut Io<'_>,
    up: impl FnOnce() -> Option<W> + Send,
) -> Option<W> {
    let reserve = elapsed_ms(io.boot);
    let mut buf = AskBuffer::new()
        .inspect_err(|e| log::error!("ask buffer: {e}"))
        .ok()?;
    let took = elapsed_ms(io.boot).saturating_sub(reserve);
    log::info!("{}", ask_audio::reserve_line(buf.capacity_bytes(), took));
    let Kit {
        mic,
        url,
        token,
        silence_ms,
    } = kit;
    let stop = AtomicBool::new(false);
    let (tx, rx) = mpsc::channel::<Pcm>();
    let boot = io.boot;
    thread::scope(|s| {
        let stop = &stop;
        let mic_job = thread::Builder::new()
            .stack_size(MIC_STACK)
            .spawn_scoped(s, move || {
                mic.stream(boot, stop, &tx).map_err(|e| e.to_string())
            })
            .inspect_err(|e| log::error!("ask mic thread: {e}"))
            .ok();
        let mut wifi_job = thread::Builder::new()
            .stack_size(WIFI_STACK)
            .spawn_scoped(s, up)
            .inspect_err(|e| log::error!("ask wifi thread: {e}"))
            .ok();
        let mut rec = Rec {
            vad: Vad::new_default(),
            rule: StopRule::new(*silence_ms),
            first_ms: None,
            press: false,
            speech_ms: None,
            speech_logged: false,
        };
        let shown = Shown::default();
        let (mut session, step) = Session::start();
        show(io, session.state(), step, &shown);
        let mut edge = ButtonEdge::default();
        let _ = edge.read(true, elapsed_t(boot));
        let mut t = EspAsk::new(boot);
        let mut upload = Upload::new(Request::new(url, token, ask_http::random()));
        let mut wifi = None;
        let stopped = loop {
            rec.press |= io
                .button
                .is_some_and(|b| edge.read(b.is_low(), elapsed_t(boot)));
            let stopped = rec.drain(&rx, &mut buf);
            if let Some(ms) = rec.speech_start() {
                log::info!("{}", ask_audio::mark_line(Mark::SpeechStart, ms));
                handle(io, &mut session, Input::SpeechStart, &shown);
            }
            if let Some(input) = stopped {
                break input;
            }
            if wifi_job.as_ref().is_some_and(ScopedJoinHandle::is_finished) {
                wifi = join(&mut wifi_job, io);
            }
            if wifi.is_some() {
                upload.send(&mut t, buf.samples());
            }
            FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
        };
        stop.store(true, Ordering::Relaxed);
        drop(rx);
        if let Some(Ok(Err(e))) = mic_job.map(ScopedJoinHandle::join) {
            log::error!("ask mic: {e}");
        }
        io.mark(Mark::Stop);
        if let Input::Stopped {
            speech_end_ms: Some(end),
            ..
        } = stopped
            && let Some(first) = rec.first_ms
        {
            let line = ask_audio::mark_line(Mark::SpeechEnd, ask_audio::audio_ms(first, end));
            log::info!("{line}");
        }
        let stop_ms = elapsed_ms(boot);
        let mut shown = shown;
        let thinking = |s: &Session| matches!(s.state(), State::Thinking { .. });
        let mut sent = false;
        if let Some(step) = session.handle(stopped, stop_ms) {
            let up_now = wifi.is_some();
            if !up_now || !thinking(&session) {
                show(io, session.state(), step, &shown);
            }
            if thinking(&session) && !up_now {
                wifi = join(&mut wifi_job, io);
            }
            if thinking(&session) && wifi.is_some() {
                sent = true;
                let mut stream = upload.stop(&mut t, buf.samples(), stop_ms);
                io.mark(Mark::UploadDone);
                log::info!("{}", stream.log_line());
                if up_now {
                    show(io, session.state(), step, &shown);
                }
                answer(io, &mut session, &mut stream, &mut t, &mut shown, &mut wifi);
            } else if thinking(&session) {
                handle(
                    io,
                    &mut session,
                    Input::Error(ErrorScreen::ServerError),
                    &shown,
                );
            }
        }
        let samples = buf.samples().len();
        log::info!("{}", ask_audio::free_line(buf.free(), samples));
        if !sent {
            halt(&mut wifi);
        }
        wait_close(io, &mut session, &mut edge, &shown);
        if wifi_job.is_some() {
            wifi = join(&mut wifi_job, io);
            halt(&mut wifi);
        }
        wifi
    })
}

fn halt<W: BorrowMut<Wifi>>(wifi: &mut Option<W>) {
    if let Some(w) = wifi.as_mut() {
        wifi::halt(w.borrow_mut());
    }
}

/// Reads the events: the question header, then the answer or the error card. Wi-Fi goes off
/// when the last event arrives, before its refresh.
fn answer<W: BorrowMut<Wifi>>(
    io: &mut Io<'_>,
    session: &mut Session,
    stream: &mut Stream<'_>,
    t: &mut EspAsk,
    shown: &mut Shown,
    wifi: &mut Option<W>,
) {
    let input = loop {
        match stream.next(t) {
            Ok(Event::Transcript { question }) => {
                io.mark(Mark::TranscriptRx);
                shown.question = question;
                handle(io, session, Input::Transcript, shown);
            }
            Ok(Event::Answer {
                style,
                question,
                answer,
            }) => {
                io.mark(Mark::AnswerRx);
                if let Some(q) = question {
                    shown.question = q;
                }
                shown.answer = Some((style, answer));
                break Input::Answer;
            }
            Ok(Event::Error(code)) => break Input::Error(AskError::from(code).screen()),
            Err(e) => {
                log::warn!("{e}");
                break Input::Error(e.screen());
            }
        }
    };
    halt(wifi);
    handle(io, session, input, shown);
}

/// Keeps the answer or the error card until its timer, a press or a touch closes it.
fn wait_close(io: &mut Io<'_>, session: &mut Session, edge: &mut ButtonEdge, shown: &Shown) {
    while session.state() != State::Closed {
        let pressed = io
            .button
            .is_some_and(|b| edge.read(b.is_low(), elapsed_t(io.boot)));
        let input = if pressed {
            Input::RightPress
        } else {
            (io.other)().unwrap_or(Input::Tick)
        };
        handle(io, session, input, shown);
        FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
    }
}
