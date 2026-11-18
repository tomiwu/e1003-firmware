# ADR 0010: Voice ask: record and detect speech on the device, answer on the home server
Status: Proposed. Date: 2026-11-18.
Requirements: `docs/prd/voice-ask.md`.

## Context
- tomiwu wants a voice question with a visual answer on the wall calendar. The right white button (GPIO 5) starts it.
- The device has a PDM microphone (data GPIO 41, clock GPIO 42, enable GPIO 38) and 8 MB PSRAM.
- Wi-Fi needs about 10 s after a deep-sleep wake. A person starts to speak at once after the press.
- Polish speech-to-text (STT), speaker recognition and a good answer need much more compute than an ESP32-S3 has.
- Children use the device. A child must get a child-safe answer.
- The project rules: the device renders all pixels and the server sends data only (PRD D7); core is pure and host-tested; no unsafe code without a reason; no personal data in the repository.

## Decision
1. Record on the device at once. The firmware starts the microphone right after the wake, before Wi-Fi and before the first refresh. It keeps up to 60 s of PCM (16 kHz, 16 bit, mono, 1,920,000 B) in PSRAM.
2. Detect speech on the device. The VAD is the pure-Rust crate earshot 1.2.2 (MIT OR Apache-2.0, no_std with `libm`) in `e1003-core`. The stop rule is pure code in core: no silence stop before speech starts (wait up to 30 s), then stop after 1.0 s of silence (tunable 600-2000 ms), a 60 s cap, and a second press always stops.
3. Stream to the home server. When Wi-Fi is up, the firmware sends the stored audio and streams the rest in one chunked `POST /ask` with a bearer token. No audio codec on the device.
At the stop the device sends the end-of-audio marker (the zero-length chunk) at once.
4. Two-step response. The response of the same `POST` is NDJSON with two events: `transcript` (the question text, sent as soon as STT is done) and then `answer` (or `error`). The device shows the question header at once over the thinking card (one partial refresh), then the full answer. No polling and no second request.
5. Do STT, speaker recognition and the answer on the home server. STT 1st choice: NVIDIA Parakeet TDT 0.6B v3 (CC-BY-4.0, multilingual with Polish and language detection), int8 ONNX on the CPU through sherpa-onnx, model kept loaded. sherpa-onnx has no true streaming mode for this model, so the server decodes VAD segments while the audio streams in ("simulated streaming"); at the marker only the last segment is left. This is what makes the 2 s target (question shown 2 s after the last spoken word) possible. 2nd choice: Whisper (faster-whisper or whisper.cpp). Last fallback: cloud STT through the server. The device does not change. The answer text can come from a cloud model through the server; only the question text and the style leave the home.
6. Ask contract v1 is the boundary. It is written in `docs/prd/voice-ask.md` section 10: request headers, the NDJSON events, answer types (`number`, `chart`, `picture`, `text`), vector drawings on a 1000 x 1000 canvas, `style` (`child_safe` or `regular`), error codes and limits. The device parses it with a typed parser (serde, unknown fields ignored), as ADR 0005. The server is not in this repository.
7. Child-safe is the fallback. The server returns `regular` only for one sure match of an enrolled adult. On the device, a missing or unknown style is child-safe. Child-safe answers show the Lucide "baby" icon (ISC licence), rasterised at build time.
8. Voice samples and voice models stay on the home server. VAD fixtures in this repository are generated (TTS and noise), never family recordings.
9. GPIO 5 wakes through EXT1 "any low" on GPIO 4 and 5. The raw ESP-IDF call and the wake-mask read are in one small audited module with `#[allow(unsafe_code)]`.

## Options not taken
- STT on the device (ESP-SR or a small model): no good Polish model fits; no speaker recognition.
- ESP-SR VAD: a C component with its own licence; no host tests in core.
- Wait for Wi-Fi, then record: the first words are lost.
- Opus or ADPCM on the device: more code and CPU; the LAN is fast enough for PCM.
- Server-rendered images: against PRD D7, larger bodies, no golden tests on the device side.
- Style decided on the device: the device cannot recognise speakers.
- One JSON answer only: the person sees nothing until the answer is ready.
- Polling or Server-Sent Events for the transcript: polling adds delay and requests; SSE adds framing for no gain.
- Bitmaps for pictures: e-paper shows vectors sharp in 16 greys; bitmaps need scaling and dithering and look grainy.

## Consequences
- The device code stays testable on the host: stop rule, session state machine (with the transcript step), VAD with fixtures, NDJSON event parser, layouts and the upload client with a fake transport.
- A fake ask server on tomiwu's Mac allows device tests before the real server exists.
- The home server needs new software (`/ask`, Whisper, speaker recognition, enrolment). Its owner is an open item.
- The feature adds about 2 MiB of PSRAM use during an ask and more awake time per ask.
- One more `allow(unsafe_code)` module in `e1003-fw`.
- A contract change needs a new contract version and a change on both sides.
