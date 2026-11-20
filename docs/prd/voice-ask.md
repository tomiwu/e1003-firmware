# PRD: voice ask (e1003-firmware feature)

Status: ACCEPTED by tomiwu on 2026-11-18. Date: 2026-11-18. Language: ASD-STE100.
Main PRD: `docs/PRD.md` (section 16 links here). Architecture decision: `docs/adr/0010-voice-ask.md`.
Source of the design: the voice-ask design session with tomiwu (questions Q1-Q17, 2026-11-15 to 2026-11-17) and the mockups v2 (kept outside the repo, because their base is a golden render).
Requirement IDs in this file start with `VA-` (for example VA-F1), so they do not mix with the IDs in `docs/PRD.md`.

## 1. Problem
1. A family member has a short question (for example "How many legs does a spider have?"). The calendar on the wall cannot answer it.
2. The device has a microphone, but the firmware does not use it (PRD section 2, non-goals of the first release).
3. Children use the device too. An answer for a child must be safe for a child.

## 2. Goal
1. A person presses the right white button and asks a question in Polish.
2. The device shows a visual answer on the full screen in a short time.
3. The answer is mostly a picture: a big number with a drawing, a chart, or a picture with one caption line.
4. A voice that the home server does not recognise as an enrolled adult always gets a child-safe answer.
5. Voice data stays in the home (device and home server). Voice samples and voice models are never in this repository.

## 3. Users
- Family members (adults and children). They ask questions and read the answers.
- tomiwu: owner. He enrolls the family voices on the home server, approves decisions and does the physical tests.
- The owner bot of this repository (device side).
- The owner of the home server software (server side). Who this is, is an open item (OI-3).

## 4. Hardware facts
| Item | Value | Source |
|---|---|---|
| Right white button | GPIO 4, active low, `Button::Home` (`bsp::BUTTON_RIGHT`). Deep sleep wake today; voice ask starts here. | `docs/input.md`, `fw/e1003-fw/src/bsp.rs`, HW 029 (#300) |
| Left white button | GPIO 5, active low, `Button::Third` (`bsp::BUTTON_LEFT`). No use in the calendar build. | same |
| Wake pins today | Deep sleep wakes on the timer and on EXT1 GPIO 4 (right button) only (`sleep.rs`). GPIO 3 is not a wake source yet (`docs/power.md`). GPIO 5 is not a wake source yet. | code at #300 |
| Microphone | PDM microphone. Data GPIO 41, clock GPIO 42, enable GPIO 38. The enable level is not confirmed. | design session; HW issue VA-01 confirms |
| PSRAM | 8 MB. Two 4 bpp framebuffers use 2,628,288 B. | `docs/PRD.md` section 10 |
| Wi-Fi | About 10 s from wake to an IP address. | device logs |
| GPIO 5 | It is an RTC GPIO on the ESP32-S3, so EXT1 can use it. | ESP32-S3 data |

## 5. User flow
1. The device sleeps and shows the calendar.
2. The person presses the right button (GPIO 4).
3. The device wakes. The firmware starts the microphone and records at once into PSRAM. It does not wait for Wi-Fi.
4. The firmware draws the "listening, wait" card over the calendar (partial refresh).
5. The person speaks. When the on-device voice activity detector (VAD) finds speech, the firmware draws the "speech" card one time (one partial refresh, no animation).
6. Wi-Fi starts at the same time. When Wi-Fi is up, the firmware sends the audio that it has, and then streams the rest.
7. The recording stops by the stop rule (section 7).
8. The firmware draws the "thinking" card (partial refresh).
9. The home server does speech-to-text (STT). As soon as STT is done, it sends the `transcript` event with the question text (section 10).
10. The firmware draws the question header at the top of the screen at once, over the calendar. The hourglass card stays (one more partial refresh).
11. The home server does speaker recognition and the answer. It sends the `answer` event in the same response.
12. The firmware draws the answer on the full screen (full refresh).
13. The answer stays 3 min, or until any button press or touch.
14. The firmware draws the normal calendar with a full refresh. Then the normal idle rule applies (120 s after the last input), and the device sleeps.

When nobody speaks, the firmware shows the "no speech" card for 5 s, and then the calendar (full refresh).
When the server or Wi-Fi fails, the firmware shows the "server error" card for 5 s, and then the calendar (full refresh).

## 6. Screens
Mockups v2 show all screens. The repo keeps no mockup PNG. Golden renders with invented data come with the layout issues.

State cards (icons only, no text; the question header strip is the only text before the answer). Each card is 800 x 900 px, centred over the calendar, with a 10 px border:
| State | Icon | Refresh |
|---|---|---|
| Listening, wait | Microphone in a ring. Under it: the stop hint (a stop square in a ring and an arrow to the right edge, which points to the right button). | partial, card area |
| Speech | Filled microphone and static level bars. Stop hint. | one partial refresh of the card; no animation |
| Thinking | Hourglass. | partial, card area |
| Thinking with question | Hourglass card, and the question header strip at the top of the screen (same font, size and position as the answer header; no style mark). | one more partial refresh, header strip only, when the `transcript` event arrives |
| No speech | Microphone in a ring, crossed. | partial; after 5 s full refresh to the calendar |
| Server error | Wi-Fi arcs, crossed. | partial; after 5 s full refresh to the calendar |

Answer screens (full screen, 1872 x 1404, base layout "3C"):
1. A 4 px frame on all answer screens.
2. Header: the question as text (one line, cut with an ellipsis), a 10 px rule under it.
3. Child-safe answers: the Lucide "baby" outline icon, 110 px, top-left, before the question. Stroke width 2.6 (thicker than the Lucide default 2.0) for e-paper.
4. Regular answers: no mark. The question starts at the left margin.
5. Body, one of these answer types:
   - `number`: a big number (and an optional unit) with a drawing next to it.
   - `chart`: a bar chart (or a line chart) with short labels and values. One bar can be highlighted.
   - `picture`: a drawing and one caption line.
   - `text`: short text. This is the fallback type. Use it only when no visual type fits.
6. Bottom-left: the close mark (a clock icon and "3 min").
7. No helper texts. No other words.

## 7. States and timings
| ID | Rule | Value |
|---|---|---|
| VA-T1 | Recording starts after the button wake | at once, before Wi-Fi and before the first panel refresh |
| VA-T2 | Wait for speech start | up to 30 s; no silence stop before speech starts |
| VA-T3 | Silence stop after speech started | 1.0 s of silence (default). Tunable: NVS key `ask_silence_ms`, range 600-2000 ms; a missing or out-of-range value gives the default. Tune it after the family test (children can pause). |
| VA-T3b | End of speech | the time of the last speech frame that the VAD finds before the stop. The firmware logs it (`ask speech_end`). |
| VA-T4 | Maximum recording length | 60 s |
| VA-T5 | Second press of the right button | always stops the recording |
| VA-T6 | No speech in 30 s | "no speech" card, 5 s, then full refresh to the calendar; no upload |
| VA-T7 | Transcript timeout | 10 s after the recording stops, no `transcript` event: the "server error" card. |
| VA-T7b | Answer timeout | 20 s after the recording stops, no `answer` event: the "server error" card. |
| VA-T8 | Answer shown | 3 min, or until any button press or touch |
| VA-T9 | Error card shown | 5 s |
| VA-T10 | Awake time | the device stays awake until the answer or the error card closes. Then the normal idle rule (`power::IDLE_S` = 120 s) applies. |
| VA-T11 | Audio format | PCM, 16 kHz, 16 bit, mono, little-endian = 32,000 B/s |

The 10 s and 20 s timeouts include the Wi-Fi connect time that is left after the recording stops.

## 7a. Time budget: question shown 2 s after the last spoken word
Time 0 is the end of speech (VA-T3b). Wi-Fi is up, and the audio before the last 1.0 s is already on the server. All values are estimates. HW issues VA-15 and VA-16 and OI-1 measure them.
| Step | Where | Starts at (ms) | Duration (ms) |
|---|---|---|---|
| Server VAD closes the speech segment (its own silence limit about 300 ms) | server | 0 | 300 |
| Server decodes the closed segment (Parakeet int8, warm, question of 2-5 s); runs while the device still waits for silence | server | 300 | 350 (overlaps) |
| Device silence wait (VA-T3) | device | 0 | 1000 |
| Device stop decision (VAD frame latency) | device | 1000 | 30 |
| Device sends the last data chunk and the end-of-audio marker at once | device | 1030 | 20 |
| LAN: tail of the audio (32 KB or less) and the marker | network | 1050 | 50 |
| Server: decode the rest after the marker (usually silence only), join the text, send the `transcript` line | server | 1100 | 100 |
| LAN: `transcript` line | network | 1200 | 20 |
| Device: parse the line, render the header strip (black and white text) | device | 1220 | 60 |
| Device: load the strip and run one partial DU refresh | panel | 1280 | 400 |
| Question header shown (target 2000 or less) | | 1680 | margin 320 |

Notes:
1. Without the server VAD overlap, the server decodes after the marker: about 1100 + 350 = 1450 ms, and the header shows at about 2030 ms. This is over the target, so the overlap (VA-D22) is necessary.
2. The strip load is 1872 x 210 px. At 4 bpp it is about 197 KB (about 160 ms at 10 MHz). A 1 bpp load is about 49 KB. The layout issue can use the 1 bpp load if the measured time is too long.
3. The panel refresh time is the largest device step. GL16 does not work on this panel (issue 212), so the header uses DU with black and white text. The full GC16 of the answer clears it.

## 8. Requirements

Functional:
- VA-F1 The right button (GPIO 4) wakes the device from deep sleep. The firmware knows which pin caused the wake.
- VA-F2 A press of the right button while the device is awake also starts an ask.
- VA-F3 The firmware records into one PSRAM buffer of 60 s (1,920,000 B). It allocates the buffer only for an ask.
- VA-F4 The firmware runs the VAD on the device, frame by frame, while it records.
- VA-F5 The stop rule (VA-T2 to VA-T5) is pure code in `e1003-core`.
- VA-F6 The firmware streams the audio to the home server when Wi-Fi is up (HTTP chunked upload). The upload can start before the recording stops.
- VA-F7 The firmware parses the response events with a typed parser (ask contract v1, section 10). A wrong event gives a typed error and the "server error" card.
- VA-F7b The firmware reads the response line by line while it arrives. It shows the question header when the `transcript` event arrives, before the `answer` event.
- VA-F8 The firmware renders all pixels. The server sends data only (PRD D7). The server sends no images.
- VA-F9 The answer style comes from the server. A missing or unknown style value is child-safe.
- VA-F10 During the answer, any button press or touch closes it. The close does not start another action (for example, the Refresh button does not fetch at this press).
- VA-F11 During "thinking", a press of the right button cancels the ask. Touch and other buttons have no effect.
- VA-F12 After the answer closes, the firmware draws the calendar from the cache with a full refresh (INIT is not needed; GC16).
- VA-F13 The firmware does not keep the audio after the upload ends. It frees the buffer.

Non-functional:
- VA-N1 Recording start: 500 ms or less from the button press to the first stored sample. Accepted 2026-11-18.
- VA-N1b Question shown: median 2 s or less from the end of speech (VA-T3b, the last spoken word) to the question header on the panel (refresh done). Accepted 2026-11-18. Budget: section 7a.
- VA-N2 Answer shown: median 8 s or less from the end of speech (VA-T3b) to the answer screen (refresh done). Accepted 2026-11-18.
- VA-N2b The targets VA-N1b and VA-N2 apply when Wi-Fi is up at the end of speech. When it is not (a short question right after a wake from deep sleep), the time counts from `ask wifi_up`, and the log gives both values. VA-D23 makes Wi-Fi faster for ask wakes. This rule holds until VA-D23 is done. **Accepted 2026-11-18** (tomiwu).
- VA-N2c Measurement: the firmware logs these events with milliseconds since boot: `ask press`, `ask first_sample`, `ask speech_start`, `ask speech_end`, `ask stop`, `ask end_marker_sent`, `ask wifi_up`, `ask upload_done`, `ask transcript_rx`, `ask question_shown`, `ask answer_rx`, `ask answer_shown`. The `*_shown` lines come after the panel refresh is done. The log times are the main numbers. The video rule (2026-11-13: "READY FOR VIDEO N", "RECORDING N", device-clock press time, at least 3 asks of each kind) confirms what the panel shows. Report the median and the maximum.
- VA-N3 PSRAM: the ask uses 2 MiB or less (audio 1,920,000 B, answer body 16 KiB, VAD state). Free PSRAM during an ask stays above 1.5 MiB.
- VA-N4 Battery: one ask uses 6 mAh or less (estimate: up to 4.5 min awake, Wi-Fi off after the answer arrives). To measure in HW issue VA-15.
- VA-N5 Privacy: the device logs no audio, no question text and no answer text. It logs sizes, timings, the answer type and the style only.
- VA-N6 Secrets: the ask token is in NVS (key `ask_token`). It is never in the repository or in a log.
- VA-N7 Code limits: each PR is about 500 changed lines or less (golden files and generated assets excluded).

## 9. Non-goals
- No speech output. The device has no voice answer.
- No wake word. Only the button starts an ask.
- No speech-to-text, speaker recognition or answer AI on the device.
- No other language than Polish in v1. The request has the `X-Ask-Lang` header, and the first-choice STT model detects the language, so more languages can come later.
- No follow-up questions or chat history on the device. One question gives one answer.
- No server code in this repository. The home server software is in another repository (OI-3).
- No voice enrolment UI on the device. Enrolment is on the home server.
- No animation on the panel.

## 10. Ask contract v1 (device side)
The device codes against this contract. ADR 0010 gives the reasons. The server owner must agree to it (OI-3). Changes need a new contract version.

### Request
`POST /ask` on the home server (base URL from NVS key `server_url`, the same host as `/data.json`).
| Header | Value |
|---|---|
| `Authorization` | `Bearer <ask_token>` (NVS) |
| `Content-Type` | `application/octet-stream` |
| `X-Ask-Contract` | `1` |
| `X-Ask-Audio` | `pcm_s16le;rate=16000;channels=1` |
| `X-Ask-Id` | 8 hex digits, random per ask |
| `X-Ask-Lang` | `pl` |
| `Transfer-Encoding` | `chunked` |

Body: raw PCM samples from the first stored sample to the stop. Chunk size 4096 B or more, except the last data chunk. Maximum body: 1,920,000 B.
End-of-audio marker: the zero-length chunk that ends the chunked body. At the stop, the device sends the last data chunk (any size) and the zero-length chunk at once. It does not wait to fill a chunk. The server treats the end of the body as the end of the audio and finishes STT at once. Then the device waits for the response events (VA-T7, VA-T7b).

### Response: two events in one streamed body (HTTP 200)
Content type `application/x-ndjson`, chunked. The body is newline-delimited JSON: one JSON object on each line, each line ends with `\n`. Each line is 16,384 B or less. Unknown fields are ignored. Strings are UTF-8. The server sends the status line and the headers when it accepts the request, before STT.

Event order:
1. `transcript`: the server sends it as soon as STT is done.
2. `answer` or `error`: the last line. The server then closes the body.

An `error` event can also come in place of the `transcript` event (for example `no_speech`).

```json
{"v":1,"id":"1a2b3c4d","event":"transcript","question":"Ile nóg ma pająk?"}
{"v":1,"id":"1a2b3c4d","event":"answer","style":"child_safe","answer":{"type":"number","value":"8","unit":"","drawing":{"shapes":[{"kind":"circle","x":500,"y":300,"r":120,"fill":"black"}]},"caption":""}}
```
(The example uses invented data.)

| Field | Rule |
|---|---|
| `v` | Integer. 1. A larger major version gives the "server error" card and a log line. |
| `id` | Same value as `X-Ask-Id`. A different value is an error. |
| `event` | `transcript`, `answer` or `error`. Another value is an error. |
| `question` (`transcript`) | The recognised question, 1-120 characters. Cut with an ellipsis to one line. |
| `style` (`answer`) | `child_safe` or `regular`. Missing or another value = `child_safe`. |
| `answer.type` (`answer`) | `number`, `chart`, `picture` or `text`. Another value is an error. |
| `question` (`answer`) | Optional. When present, it replaces the transcript text in the answer header. |

Order errors: an `answer` event before the `transcript` event, a second `transcript` event, or a line after the last event is an error. A body that ends before the last event is an error.

Answer types:
| Type | Fields | Limits |
|---|---|---|
| `number` | `value` (string), `unit`?, `drawing`?, `caption`? | `value` 1-8 characters; `unit` 0-8; caption 0-80 |
| `chart` | `kind` (`bar` or `line`), `labels[]`, `values[]` (numbers), `unit`?, `highlight`? (index), `caption`? | 2-12 points; label 1-4 characters; same count of labels and values |
| `picture` | `drawing`, `caption` | caption 1-80 characters, one line |
| `text` | `text` | 1-200 characters, at most 4 lines on the screen |

Drawing (vector shapes; the device draws them):
- Canvas: 1000 x 1000 units. The device scales it into the drawing area.
- `shapes[]`: 1-64 shapes. All points together: 512 or less.
- Shape kinds: `circle` (`x`, `y`, `r`), `rect` (`x`, `y`, `w`, `h`), `line` (`points[]`, `width`), `polygon` (`points[]`), `arc` (`x`, `y`, `r`, `start`, `end` in degrees, `width`).
- `fill` and `stroke`: `black`, `dark`, `light` or `white`. Default stroke `black`, default fill none.
- A drawing outside the limits is an error for `picture`. For `number` the device drops the drawing and shows the number alone.

### Error responses
Before the stream starts: HTTP status 4xx or 5xx with the body `{"v":1,"id":"...","error":"<code>"}` (codes `bad_audio`, `unauthorized`, `too_long`, `busy`).
After the stream starts: an `error` event line `{"v":1,"id":"...","event":"error","error":"<code>"}` (codes `no_speech`, `stt_failed`, `answer_failed`). The HTTP column below is for the status-code form only.
| Code | HTTP | Screen |
|---|---|---|
| `no_speech` | 422 | no speech |
| `bad_audio` | 400 | server error |
| `unauthorized` | 401 | server error |
| `too_long` | 413 | server error |
| `busy` | 503 | server error |
| `stt_failed` | 502 | server error |
| `answer_failed` | 502 | server error |
| any other code, no body, a broken stream, or a timeout (VA-T7, VA-T7b) | - | server error |

### Server rules that the device depends on
1. The server returns `regular` only when exactly one enrolled adult voice matches with high confidence. Unknown voices, unsure matches, children and two or more voices give `child_safe`.
2. The server deletes the audio after the answer. It keeps no question or answer text in logs by default (decision VA-D12).
3. Voice samples and voice models stay on the home server. They never go into this repository, an issue, a PR or a cloud service, unless tomiwu approves it.
4. The server sends the `transcript` event at once after STT. It does not wait for speaker recognition or the answer.
5. The server keeps the STT model loaded in memory (no model load per ask), so VA-N1b can pass.
5b. The server runs incremental STT while the audio streams in (VA-D22). At the end-of-audio marker, only the last open segment needs decoding.
6. The server can call a cloud model for the answer text. Then it sends only the question text and the style, never the audio or a speaker name.

## 11. Privacy rules
1. No voice recording of a family member enters this repository, an issue or a PR. VAD test fixtures are generated (VA-D7).
2. Device test recordings stay on tomiwu's Mac. They are deleted after the test. The bot does not copy them to the box.
3. No family names, LAN addresses, host names or the SSID in docs, issues or code. The docs say "the home server".
4. The device logs no question text, no answer text and no audio data (VA-N5).
5. Photos and videos of the answer screen are not uploaded to issues. Results are described by UI state only.

## 12. Memory and power budget
| Item | Where | Size |
|---|---|---|
| Front and back framebuffers (existing) | PSRAM | 2,628,288 B |
| Audio buffer, 60 s | PSRAM, only during an ask | 1,920,000 B |
| I2S DMA buffers | internal SRAM | 8 KiB or less |
| VAD state and frame buffer | internal SRAM or PSRAM | 16 KiB or less (measure) |
| Response line buffer | PSRAM | 16,384 B or less (one line) |
| Parsed answer and drawing | PSRAM heap | 32 KiB or less |
| Baby icon mask (110 x 110, 4 bpp) | flash | 6,050 B |
| Free PSRAM during an ask | | more than 1.5 MiB |

Power, one ask (estimate, to measure in HW issue VA-15):
1. Recording and Wi-Fi: up to 60 s.
2. Waiting for the answer: up to 20 s.
3. Answer shown: up to 180 s. Wi-Fi is off in this time.
4. Microphone enable (GPIO 38) is off outside the recording.

## 13. Risks
| ID | Risk | Effect | Mitigation |
|---|---|---|---|
| VA-R1 | Speaker recognition of children is not reliable (child voices change, short questions). | A child gets a regular answer. | Fail-safe: only a sure match of one enrolled adult gives `regular`. Re-enrol each 6 months. Family test with each person (VA-16). |
| VA-R2 | The "speech" card (one partial refresh) is not useful, or it disturbs the person. tomiwu doubts it. | Bad user experience. | Family test in HW issue VA-15. Fallback: skip the speech card and keep the "listening, wait" card until "thinking". |
| VA-R3 | Home server load: the camera recording runs on the same host. Whisper can slow it down or be slow. | Late answers or lost camera frames. | Measure first (OI-1). Run STT with a low priority. Fallback VA-D4: cloud STT through the server. |
| VA-R4 | The home server CPU, RAM and GPU are unknown. | VA-N2 can fail. | OI-1 measurement before the server work starts. |
| VA-R5 | The PDM pins or the enable level are wrong. | No audio. | HW issue VA-01 comes first. |
| VA-R6 | The VAD misses quiet speech or child speech, or noise starts it. | Early stop or no stop. | The 60 s cap and the second press stop it in all cases. Tune the threshold with generated fixtures and with the device test. |
| VA-R7 | EXT1 "any low" on two pins needs a raw ESP-IDF call (`unsafe`). | Rule conflict (no unsafe). | VA-D2: one small audited module. |
| VA-R8 | Battery life goes down. | More charging. | Wi-Fi off after the answer; measure in VA-15. |
| VA-R9 | The audio goes over plain HTTP on the LAN. | Another LAN device can read it. | Bearer token; LAN only. HTTPS is an open item (OI-5). |
| VA-R11 | The home server CPU cannot meet the 2 s budget (section 7a). | The question shows later. | Fallback 1 (accepted by tomiwu): question shown 3.5 s or less (median) from the end of speech. Fallback 2: cloud streaming STT through the home server. OI-1 measures the "last chunk to transcript" time. |
| VA-R12 | Wi-Fi is not up at the end of a short question after a deep-sleep wake (about 10 s today). | VA-N1b fails for these asks. | VA-D23 (fast reconnect). The log gives the time from `ask wifi_up`. |
| VA-R13 | A 1.0 s silence stop cuts a child who pauses. | The question is cut. | VA-T3 is tunable (600-2000 ms); tune it after the family test. If a question is cut, the person asks again. |
| VA-R10 | A cloud answer model gives an answer that is not child-safe. | A child sees a bad answer. | The server sends the style to the model and checks the answer. The server owner owns this rule. |

## 14. Decisions (veto allowed)
Each decision has a default. The work continues with the default until tomiwu vetoes it. Rows marked **Accepted** are tomiwu decisions; they are not open to veto.
| # | Question | Options | Default | Reason |
|---|---|---|---|---|
| VA-D1 | Which button starts an ask | right white (GPIO 4) / left white / touch | Right white button, GPIO 4 (Q1) | Confirmed on device (#300). |
| VA-D2 | How GPIO 5 wakes the device | EXT1 "any low" on GPIO 4 and 5 through one small audited `unsafe` module / EXT0 on GPIO 5 and EXT1 on GPIO 4 / upstream safe wrapper | EXT1 "any low" on GPIO 4 and 5 in one small module with `#[allow(unsafe_code)]` and a comment. The same module reads the wake pin mask. | One mechanism for all button wakes. The open point in `docs/power.md` gets the same answer. GPIO 3 can join later. |
| VA-D3 | VAD | earshot (pure Rust) / ESP-SR VAD (C component) / own energy detector | earshot 1.2.2 (MIT OR Apache-2.0), no_std with `libm` | Runs in `e1003-core` on the host, so host tests with fixtures are possible. No C component, no extra licence. Fallback: energy detector. |
| VA-D4 | STT model and host | Parakeet TDT 0.6B v3 / Whisper / cloud STT | 1st choice: NVIDIA Parakeet TDT 0.6B v3 (multilingual, 25 European languages with Polish, automatic language detection; licence CC-BY-4.0, checked 2026-11-18 on the model card) on the home server CPU, int8 ONNX through sherpa-onnx (or onnx-asr), model kept loaded. 2nd choice: Whisper (faster-whisper or whisper.cpp). Last fallback: cloud STT through the home server. OI-1 measures 1st and 2nd choice. | Public CPU tests show Parakeet int8 at about 20x real time with about 0.9 GB RAM, much faster than Whisper large-v3-turbo on the same CPU. Audio stays in the home. Language detection is free for later. The device does not change. CC-BY-4.0 needs attribution in the server docs. |
| VA-D5 | Answer AI | on the home server / cloud through the home server | Cloud model through the home server; question text and style only. **Accepted 2026-11-18** (tomiwu). | Quality. No audio leaves the home. |
| VA-D6 | Audio format | PCM 16 kHz 16 bit / Opus / ADPCM | PCM 16 kHz, 16 bit, mono, chunked HTTP | Whisper input rate. No encoder on the device. LAN bandwidth is enough. |
| VA-D7 | VAD test fixtures | generated (TTS and synthetic noise) / public CC0 speech clips / family recordings | Generated by a script (`scripts/gen-vad-fixtures.sh`): Polish TTS speech (espeak-ng), silence, noise and mixes (sox). 512 KiB or less in total. The owner bot runs the script and commits the fixtures before VA-05, so the loop needs no TTS tool. Family recordings are not allowed. | Privacy rule. Reproducible. |
| VA-D8 | Pictures in answers | vector shapes in JSON / 1 bpp bitmap / icon set on the device | Vector shapes (section 10). **Accepted 2026-11-18** (tomiwu). | The e-paper panel draws vectors sharp at full resolution in 16 greys. A bitmap needs scaling and dithering, and it looks grainy. PRD D7: the server sends no images. Small body. |
| VA-D9 | Answer style | device decides / server decides | Server decides. The device shows the style and treats a missing or unknown value as child-safe. **Accepted 2026-11-18** (tomiwu). | Speaker recognition runs on the server. Fail-safe on the device. |
| VA-D10 | Child-safe mark | none / size change / icon | Lucide "baby" outline icon, 110 px, stroke 2.6, top-left; regular answers have no mark (Q16, "4 baby") | tomiwu decision. The mark does not depend on size. |
| VA-D11 | Icon asset | draw with primitives / rasterise the SVG at build time | Rasterise `assets/icons/lucide-baby.svg` to a 4 bpp mask at build time (as the font atlas). Keep the ISC licence text in `assets/icons/`. | Exact Lucide shape. ADR 0006 allows a bitmap when a primitive icon is too complex. |
| VA-D12 | Server data retention | keep audio / delete audio; log text / no text | Delete audio after the answer. No question or answer text in server logs. Timings and style only. | Privacy. |
| VA-D13 | Auth of `/ask` | none (as `/data.json`) / bearer token | Bearer token in NVS (`ask_token`) | Audio is more private than calendar data. |
| VA-D14 | Speech card | show / skip | Show (one partial refresh), then family test | tomiwu doubts it, so VA-15 tests it. |
| VA-D15 | Press during "thinking" | ignore / cancel | Right button cancels; other inputs have no effect | A person can stop a wrong question. |
| VA-D16 | Refresh modes | | Cards: partial GC16 on the card area (GL16 does not work on this panel, issue 212); speech card: one partial DU on the card area; question header: one partial DU on the header strip, black and white text; answer: full GC16; close: full GC16 to the calendar | Partial content uses GC16 as the refresh policy does after issue 212. DU is the fastest mode for the 2 s budget. The full refresh at close clears ghosting. |
| VA-D17 | Upload retry | none / one retry | One retry of the full buffer when the connection fails before the `transcript` event and time is left in VA-T7 | The buffer is still in PSRAM. |
| VA-D18 | Two-step response (transcript first) | NDJSON events in the response of the same `POST` / Server-Sent Events / device polls a second URL / two requests | NDJSON events (`transcript`, then `answer` or `error`) in the chunked response of the same `POST /ask` | One connection and no extra round trip, so the question shows at once. Polling adds delay (up to one poll period) and more requests and Wi-Fi time. SSE adds a framing layer and gives nothing more here. A line-based parser is small and easy to test with a fake transport. |
| VA-D19 | Start point of the time targets | last spoken word / recording stop | Last spoken word: the end of speech found by the device VAD (VA-T3b), logged as `ask speech_end`. **Accepted 2026-11-18** (tomiwu). | This is what the person feels. |
| VA-D20 | Question header before the answer | no header / header without mark / header with mark | Header strip without the style mark, black and white text, one partial DU refresh of the strip | The style comes with the `answer` event. A mark that shows and then changes is confusing. DU is fast (section 7a). |
| VA-D21 | End of the audio | wait for a full chunk / explicit end-of-audio marker at once | At the stop the device sends the last data chunk and the zero-length chunk at once (section 10) | Every ms counts in the 2 s budget. The server knows at once that the audio is complete. |
| VA-D22 | Server STT while the audio streams in | decode after the end of the audio / incremental decode of VAD segments / true streaming model | Incremental: the server runs its own VAD (for example Silero VAD, silence limit about 300 ms) on the incoming audio and decodes each closed segment with Parakeet TDT 0.6B v3 at once (sherpa-onnx "simulated streaming"). At the end-of-audio marker it decodes only the open rest and joins the text. | sherpa-onnx has no true streaming mode for Parakeet TDT v3 (it is an offline model). Its own examples use VAD segments plus the offline recognizer. The segment decode overlaps with the 1.0 s device silence wait (section 7a). True streaming models in sherpa-onnx (for example streaming Zipformer) have no checked Polish model; that is the fallback to check in OI-1. |
| VA-D23 | Wi-Fi time on an ask wake | normal connect (about 10 s) / fast reconnect | Fast reconnect for ask wakes: keep the last channel and BSSID, reuse the IP lease or a static IP from NVS (never in the repo); target Wi-Fi up 3 s or less after the press | A short question ends about 3-5 s after the press. |

## 15. Test decisions
Fixed before issues exist. All host tests run in CI with no network.
1. Stop-rule state machine (host, `e1003-core::ask::stop_rule`): table tests for each rule VA-T2 to VA-T5, with the default silence (1000 ms) and with the range ends (600 ms, 2000 ms). Input is a list of (time, speech yes/no, button press). The rule gives the end-of-speech time (VA-T3b). Property tests: the recording never runs longer than 60 s, it never stops on silence before speech starts, and a silence setting outside 600-2000 ms gives the default.
2. Ask session state machine (host, `e1003-core::ask::session`): table tests for every state and every event (press, touch, timer, transcript, answer, error, timeout). States: Recording, Thinking, ThinkingWithQuestion, Answer, ErrorCard, Closed. Each transition has an expected refresh plan (area and mode); the transcript gives exactly one partial refresh of the header strip. The 10 s, 20 s, 3 min and 5 s timers are tested with a fake clock.
3. VAD with fixtures (host): the generated fixtures (VA-D7) run through the VAD wrapper and the stop rule. Each fixture has an expected result (speech start time and stop time, each with a tolerance of 100 ms). The fixture generator script is in the repo. The owner bot runs it; the loop uses the committed files. The fixtures are committed with a `_note` file that says they are generated.
4. Layout golden renders (host, `e1003-sim`): one PNG for each state card, one for the thinking screen with the question header, and one for each answer type, with child-safe and regular variants, from invented contract fixtures. Byte-for-byte compare, as PRD section 12 item 3.
5. Contract tests (host): valid and invalid NDJSON fixtures for every event, every answer type, every limit, every error code and every order error (answer before transcript, two transcripts, line after the last event, cut stream). A valid fixture must parse. An invalid fixture must give a typed error. A property test splits a valid body at random byte positions; the line parser gives the same events.
6. End-of-audio marker (host): the fake transport records the chunks; at the stop the last data chunk and the zero-length chunk come in the same step, with no wait.
6b. Fake server (host): the ask client in core works through a small trait (`AskTransport`). A fake transport tests the chunked upload, the event stream (transcript first, then answer), the two timeouts (VA-T7, VA-T7b), the retry (VA-D17) and the error mapping. No socket.
7. Fake server (device tests): `scripts/device/fake-ask-server.py` runs on tomiwu's Mac on the LAN. It answers with fixture NDJSON events and can delay each event or fail on request. The device tests use it before the real home server exists. It stores no audio; it counts bytes only.
8. Device tests (label `hardware`, tomiwu does the physical steps):
   1. First: microphone test (VA-01). Pins, enable level, sample rate, levels of silence, a test tone and speech. The recording stays on the Mac.
   2. Button wake (VA-03): the right button wakes the device; the wake reason is right; recording start time (VA-N1).
   3. Speech card partial refresh (VA-15): the card shows one time; no ghosting; family test of the card.
   4. Timings by log and video (VA-N1, VA-N1b, VA-N2; method VA-N2c; budget section 7a, each step from the log): the tap and latency rule (2026-11-13) applies. Before each press the bot sends "READY FOR VIDEO N", waits for "RECORDING N", and logs the device-clock press time. At least 3 presses of each kind. The log timings are the main numbers.
   5. Static look of each screen: photo handshake, described by UI state only.
9. Coverage: the new core modules keep the 80 % line limit. `e1003-fw` code stays thin; decisions are in core.

## 16. Open items
| ID | Item | Default until it is closed | Needs |
|---|---|---|---|
| OI-1 | Measure the home server: CPU, RAM, GPU, OS (read-only commands). Then a short timing test with `nice` on short Polish samples of 2 s, 4 s and 8 s (invented text, TTS or a public sample; no family voice): Parakeet TDT 0.6B v3 int8 (sherpa-onnx, model warm) against Whisper (faster-whisper or whisper.cpp). Record load time, warm decode time, RAM, CPU load, and the "last chunk to transcript" time with incremental decode (VA-D22). Check a Polish streaming model for fallback 2. Nothing is installed on the home server without tomiwu's OK. | No server work starts. VA-D4 order stays. | tomiwu's OK for the read-only check and for any test install |
| OI-2 | Confirm the microphone pins and the enable level. | Data GPIO 41, clock GPIO 42, enable GPIO 38, active high | HW issue VA-01 |
| OI-3 | Who owns the home server software for `/ask` (repository, bot). The owner bot of this repo does not change other bots' repositories. | The calendar server owner (Kalendarz Rodzinny) is asked first, with this contract. | tomiwu's decision |
| OI-4 | Enrolment text and enrolment procedure (one Polish text read by each family member). | A short public-domain Polish text, about 60 s per person, on the home server only | server owner, tomiwu |
| OI-5 | HTTPS for `/ask` on the LAN. | Plain HTTP with a bearer token (VA-D13) | server owner |
| OI-6 | Which cloud answer model and its cost limit. | Decided by the server owner; question text only | tomiwu (money) |
| OI-7 | Speech card keep or drop (VA-D14). | Keep | family test VA-15 |
| OI-8 | Child-safe content rules for the answer model. | Server owner writes them; tomiwu approves | tomiwu |

## 17. Proposed issue slices
Do not create these issues before tomiwu validates this list. All issues start with `needs-validation`. Sizes: S < 200 lines, M 200-500 lines. "VA-NN" is the draft order; GitHub numbers come when the issues exist.
| Order | Title | Size | Labels | Blocked by | Verification (one line) |
|---|---|---|---|---|---|
| VA-01 | HW: microphone capture test on the device (feature `mic-test`) | S | `hardware`, `priority: critical` | - | The serial log shows the RMS level of silence, a 1 kHz tone and speech; the enable level and the 16 kHz rate are confirmed; the recording stays on the Mac. |
| VA-02 | Firmware: GPIO 5 as a deep-sleep wake source and wake-pin reason | S | `Sandcastle`, `priority: high` | - | Host test of the pin-mask to wake-reason map; xtensa build passes; the audited unsafe module is the only new `allow(unsafe_code)`. |
| VA-03 | HW: right button wake and recording-start time (video) | S | `hardware`, `priority: high` | VA-01, VA-02 | 3 videos per press kind; the log shows wake reason "right button" and the first sample 500 ms or less after the press. |
| VA-04 | Core: ask stop-rule state machine (tunable silence, end-of-speech time) | S | `Sandcastle`, `priority: high` | - | `cargo test -p e1003-core ask::stop_rule` passes with table and property tests for VA-T2 to VA-T5, the 600-2000 ms range and the end-of-speech time. |
| VA-05 | Core: VAD wrapper (earshot) and generated fixtures | M | `Sandcastle`, `priority: high` | VA-04 | The fixture tests give speech start and stop within 100 ms of the expected values; the fixtures and their `_note` file are in the repo. |
| VA-06 | Core: ask contract v1 model, NDJSON event parser and typed errors | M | `Sandcastle`, `priority: high` | - | All valid NDJSON fixtures parse in order (transcript, then answer); each invalid or out-of-order fixture gives its typed error; random split points give the same events; a missing style parses as child-safe. |
| VA-07 | Core: ask session state machine (with the transcript step) and refresh plan | M | `Sandcastle`, `priority: high` | VA-04, VA-06 | Table tests cover every state and event with a fake clock (10 s, 20 s, 3 min, 5 s); the transcript gives one header-strip partial refresh. |
| VA-08 | Core: state cards and the question header strip | M | `Sandcastle`, `priority: medium` | - | Six golden PNGs in `e1003-sim` (five cards and thinking with the question header) match byte for byte. |
| VA-09 | Core: answer frame, header, baby mark, close mark and the number answer | M | `Sandcastle`, `priority: medium` | VA-06 | Golden PNGs for the number answer, child-safe and regular; `THIRD_PARTY.md` lists the rasterised mask next to the Lucide SVG (ISC; the SVG and the licence file are already in `assets/icons/`). |
| VA-10 | Core: chart answer | S | `Sandcastle`, `priority: medium` | VA-09 | Golden PNGs for a bar chart with a highlight and a line chart. |
| VA-11 | Core: drawing shapes, picture answer and text answer | M | `Sandcastle`, `priority: medium` | VA-09 | Golden PNGs for a picture answer and a text answer; shape-limit tests pass. |
| VA-12 | Firmware: PDM microphone driver into a PSRAM buffer | M | `Sandcastle`, `priority: high` | VA-01 | xtensa build passes; the buffer is allocated per ask and freed after the upload; the enable pin is low outside the recording. |
| VA-13 | Core and firmware: ask client (chunked POST, end-of-audio marker, streamed NDJSON response, token, two timeouts, retry) | M | `Sandcastle`, `priority: high` | VA-06 | Fake-transport tests cover upload, the marker sent at once at the stop, the transcript then answer events, both timeouts, retry and every error code; no socket in tests. |
| VA-14 | Firmware: ask flow wiring, `ask_silence_ms` from NVS, timing log lines and the Mac fake ask server script | M | `Sandcastle`, `priority: high` | VA-02, VA-05, VA-07, VA-08, VA-09, VA-12, VA-13 | xtensa build passes; the log lines of VA-N2c exist (with `speech_end` and `end_marker_sent`); `scripts/test-device-scripts.sh` tests the fake server script (NDJSON events with delays) offline. |
| VA-15 | HW: end-to-end ask with the fake server (timings, question header, speech card, battery) | S | `hardware`, `priority: high` | VA-03, VA-10, VA-11, VA-14, VA-17 | Videos with at least 3 asks of each kind; log timings for VA-T1 to VA-T9 and each device step of section 7a (fake server answers at once); the question header shows before the answer; family look test of the speech card; one-ask battery estimate. |
| VA-16 | HW: end-to-end ask with the home server and speaker recognition (family test) | S | `hardware`, `priority: medium` | VA-15, OI-1, OI-3 (server work) | Each enrolled person asks 3 questions; median question time 2 s or less and answer time 8 s or less from the end of speech (VA-N2c); children's pauses checked against VA-T3; unknown voices and children always get the baby mark; results described by UI state only. |
| VA-17 | Firmware: fast Wi-Fi reconnect for ask wakes (channel, BSSID, lease reuse) | S | `Sandcastle`, `priority: medium` | VA-02 | xtensa build passes; host tests of the kept Wi-Fi state encode and decode; HW VA-15 logs `ask wifi_up` 3 s or less after the press. |

Notes:
1. VA-01 needs a small test feature in `fw/e1003-fw` (as `test-pattern`). The owner bot writes it by hand in the same issue, because the loop never takes a `hardware` issue.
2. The item "measure the home server" (OI-1) is not an issue in this repository. The owner bot does it after tomiwu's OK.
3. The server side (`/ask`, Whisper, speaker recognition, enrolment) is outside this repository (OI-3).
