#![deny(unsafe_code)]

mod adc;
mod ask_audio;
mod ask_flow;
mod ask_http;
mod banner;
mod battery;
mod boot_log;
mod bsp;
mod cache;
mod display;
mod ext1_wake;
#[cfg(feature = "fixture-home")]
mod fixture_home;
#[cfg(feature = "fixture-home")]
mod fixture_home_time;
mod http;
mod mic;
#[cfg_attr(
    not(feature = "mic-test"),
    expect(dead_code, reason = "the level report is for mic-test")
)]
mod mic_level;
mod mode_table;
mod ota;
mod partial_settings;
mod refresh;
mod rtc;
mod sleep;
mod stack;
mod test_pattern;
mod touch;
mod wifi;
mod wifi_config;
mod wifi_kept;
mod wifi_ready;

use e1003_core::ask::session::Input as AskInput;
use e1003_core::clock::{self, DateTime, RtcError};
use e1003_core::contract::{Data, Date, InfoSlotSchedule};
use e1003_core::fetch::{self, FetchError};
use e1003_core::home::{Action, BootView, Home, Mark, ViewState, apply_mark, area, press_hash};
use e1003_core::idle_dot::{TouchReady, dot_on};
use e1003_core::input::{
    self, ButtonAction, ButtonEdge, Highlight, Hold, HoldStep, Mirror, RefreshHold, Tap, TouchFlow,
};
use e1003_core::layout::Rect;
use e1003_core::offline_screen::OfflineView;
use e1003_core::power::{self, BootAction, BootInput, CacheInfo, Ext1WakeReason, Wake};
use e1003_core::refresh_policy::{LocalTime, RefreshReason, idle_full_plan, qr_reason};
use e1003_core::status::{StatusInput, fnv1a, status_icons, wifi_bars};
use e1003_core::time_source::{self, PaintKind, TimeSource};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Gpio3, Gpio5, PinDriver, Pull};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    let boot = std::time::Instant::now();
    log::info!(
        "{}",
        banner::boot_line(
            &format!("{}+{}", env!("CARGO_PKG_VERSION"), env!("E1003_BUILD")),
            it8951_driver::PANEL_WIDTH,
            it8951_driver::PANEL_HEIGHT
        )
    );
    let p = match Peripherals::take() {
        Ok(p) => p,
        Err(e) => {
            log::error!("peripherals: {e}");
            return;
        }
    };
    let pins = p.pins;
    #[cfg(feature = "mic-test")]
    return mic_test::run(boot, p.spi2, p.i2s0, pins);
    let display_pins = display::DisplayPins {
        sclk: pins.gpio7,
        miso: pins.gpio8,
        mosi: pins.gpio9,
        cs: pins.gpio10,
        panel_en: pins.gpio11,
        rst: pins.gpio12,
        hrdy: pins.gpio13,
        ite_en: pins.gpio21,
    };
    if cfg!(feature = "test-pattern") {
        return test_pattern::run(boot, p.spi2, display_pins, pins.gpio4);
    }
    if cfg!(feature = "mode-table") {
        return mode_table::run(boot, p.spi2, display_pins, pins.gpio4);
    }
    #[cfg(feature = "fixture-home")]
    return fixture_home::run(boot, p.spi2, display_pins, pins.gpio4);
    let mut rtc = rtc::Rtc::new(p.i2c0, pins.gpio19, pins.gpio20)
        .inspect_err(|e| log::error!("i2c: {e}"))
        .ok();
    let boot_time = rtc.as_mut().map(rtc::Rtc::read);
    let mut ts = boot_rtc_time(boot_time.as_ref());
    if let Some(utc) = ts.utc() {
        log::info!("rtc local {}", stamp(clock::to_local(utc)));
    }
    let wake = sleep::wake_cause();
    let ext1 = ext1_wake::reason();
    if let Some(line) = ext1_wake::detail_line(wake, ext1) {
        log::info!("{line}");
    }
    let nvs = EspDefaultNvsPartition::take()
        .inspect_err(|e| log::error!("nvs: {e}"))
        .ok();
    let mut counters = nvs.as_ref().map(sleep::load_counters).unwrap_or_default();
    let mut panel = display::Panel::new(p.spi2, display_pins)
        .inspect_err(|e| log::error!("display pins: {e}"))
        .ok();
    let home = sleep::home_button(pins.gpio4)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_HOME))
        .ok();
    let mic_pins = mic::MicPins {
        data: pins.gpio41,
        clock: pins.gpio42,
        enable: pins.gpio38,
    };
    let mut ask = ask_flow::Kit::new(nvs.as_ref(), p.i2s0, mic_pins);
    let mut modem = Some(p.modem);
    let ask_wake = wake == Wake::Button && ext1 == Ext1WakeReason::AskButton;
    let asked = match ask.as_mut().filter(|_| ask_wake) {
        Some(kit) => {
            ask_flow::log_press(boot);
            let got = std::sync::OnceLock::new();
            let (modem, nvs) = (modem.take(), nvs.clone());
            let up = || {
                let (outcome, w) = match (modem, EspSystemEventLoop::take(), nvs) {
                    (Some(m), Ok(sysloop), Some(nvs)) => wifi::connect_ask(m, sysloop, nvs),
                    _ => (wifi_config::Outcome::Failed, None),
                };
                let _ = got.set(outcome);
                w
            };
            let mut none = ask_flow::no_other;
            let mut io = ask_flow::Io {
                boot,
                panel: panel.as_mut(),
                counters: &mut counters,
                button: home.as_ref(),
                other: &mut none,
            };
            let w = ask_flow::run(kit, &mut io, up);
            let outcome = got.into_inner().unwrap_or(wifi_config::Outcome::Failed);
            Some((outcome, w, elapsed_ms(boot)))
        }
        None => None,
    };
    let utc_boot = ts.utc();
    let today = ts.today();
    let cached = if ts.cache_ok() { read_cache() } else { None };
    let battery = adc::battery_percent(p.adc1, pins.gpio1, pins.gpio40);
    let state_hash = match (utc_boot, cached.as_ref()) {
        (Some(utc), Some(c)) => {
            boot_home(&c.shown(), utc, false, false, battery).state_hash(c.hash)
        }
        _ => 0,
    };
    let plan = power::boot_plan(&BootInput {
        wake,
        today,
        now: utc_boot.map_or(0, clock::to_unix),
        cache: cached.as_ref().map(|c| c.info),
        state_hash,
        counters,
    });
    let plan = if asked.is_some() {
        BootAction::DrawCache
    } else {
        plan
    };
    log::info!("{}", crate::partial_settings::boot_line());
    log::info!("wake {wake:?}, boot plan {plan:?}");
    let mut timing = boot_log::BootTiming {
        display: mark(boot),
        ..boot_log::BootTiming::default()
    };
    let mut ctx = PaintCtx {
        boot,
        wake,
        utc: utc_boot,
        counters,
        offline: false,
        battery,
        last_qr: None,
        dot: false,
    };
    if plan == BootAction::DrawCache
        && let Some(panel) = panel.as_mut()
    {
        let shown = cached.as_ref().map(CacheRead::shown);
        timed_paint(panel, &mut ctx, shown.as_ref(), &mut timing);
    }
    let net = asked.is_none();
    let idle_from = asked.as_ref().map_or(0, |&(.., closed_ms)| closed_ms);
    let (outcome, mut wifi) = match (asked, modem, EspSystemEventLoop::take(), nvs.clone()) {
        (Some((outcome, w, _)), ..) => (outcome, w),
        (None, Some(modem), Ok(sysloop), Some(nvs)) => wifi::connect(modem, sysloop, nvs),
        _ => (wifi_config::Outcome::Failed, None),
    };
    log::info!("{outcome}");
    log_stack("wifi start");
    let mut offline = outcome.offline();
    let valid_rtc = time_source::fetch_before_sntp(ts);
    let mut sntp = None;
    if net && !offline {
        timing.wifi = mark(boot);
        sntp = rtc::sntp_start();
        let wait_s = time_source::sntp_wait_cap_s(ts);
        if wait_s > 0 {
            ts = wait_apply_sntp(ts, sntp.as_ref(), wait_s, rtc.as_mut());
            timing.sntp = mark(boot);
        }
    }
    let fetch_utc = time_source::utc_for_fetch(ts).or_else(|| {
        cached
            .as_ref()
            .and_then(|c| clock::from_unix(c.info.last_good))
    });
    let mut fetched = None;
    if net
        && !offline
        && let Some(utc) = fetch_utc
    {
        match fetch_month(nvs.as_ref(), utc) {
            Ok((f, http_date)) => {
                ts = time_source::merge_http_date(ts, http_date);
                let stamp_utc = ts.utc().unwrap_or(utc);
                fetched = Some(f.with_last_good(clock::to_unix(stamp_utc)));
            }
            Err(e) => offline = e.offline(),
        }
        timing.fetch = mark(boot);
        log_stack("fetch");
    }
    if net && !offline && valid_rtc {
        ts = wait_apply_sntp(ts, sntp.as_ref(), bsp::SNTP_TIMEOUT_S, rtc.as_mut());
        timing.sntp = mark(boot);
    }
    let now = ts.utc();
    if let Some(w) = wifi.as_mut() {
        wifi::halt(w);
    }
    if power::needs_draw_after_fetch(
        plan,
        wake,
        cached.as_ref().map(|c| c.hash),
        fetched.as_ref().map(|f| f.hash),
    ) && let Some(panel) = panel.as_mut()
    {
        ctx.utc = now;
        ctx.offline = offline;
        let shown = fetched
            .as_ref()
            .map(Fetched::shown)
            .or_else(|| cached.as_ref().map(CacheRead::shown));
        if wake == Wake::Timer
            && let (Some(s), Some(utc)) = (shown.as_ref(), now)
        {
            let mut home = boot_home(s, utc, ctx.offline, false, ctx.battery);
            if let Some(reason) = home.reset_lower_widget_on_fetch(wake) {
                log::info!("{}", e1003_core::slot::lower_widget_log_line(reason));
            }
        }
        timed_paint(panel, &mut ctx, shown.as_ref(), &mut timing);
    }
    log::info!("{}", boot_log::timing(&timing));
    if net
        && !offline
        && let (Some(nvs), Some(utc)) = (nvs.as_ref(), now)
    {
        boot_ota(wifi.as_mut(), nvs, clock::to_local(utc).date, false);
    }
    let counters = ctx.counters;
    let icons = status_icons(StatusInput {
        offline,
        ..StatusInput::default()
    });
    let bars = outcome.rssi().map_or(0, wifi_bars);
    log::info!("status: offline {}, wifi bars {bars}", icons.offline);

    if let Some(Err(e)) = nvs.as_ref().map(|n| sleep::save_counters(n, &counters)) {
        log::warn!("kept counters: {e}");
    }
    let touch = touch::Touch::new(pins.gpio48, pins.gpio2)
        .inspect_err(|e| log::error!("touch: {e}"))
        .ok();
    let mut ui = Ui {
        rtc: rtc.as_mut(),
        touch,
        touch_ready: TouchReady::default(),
        wifi: wifi.as_mut().filter(|_| !offline),
        nvs: nvs.as_ref().filter(|_| !offline),
        panel: panel.as_mut(),
        data: fetched.or_else(|| cached.map(CacheRead::into_fetched)),
        view: None,
        paint: ctx,
        flow: TouchFlow::default(),
        highlight: Highlight::default(),
        finger: None,
        hold: None,
        ask,
    };
    idle(&mut ui, home.as_ref(), pins.gpio3, pins.gpio5, idle_from);
    let wake_s = ui.wake_s();
    let counters = ui.paint.counters;
    if let Some(Err(e)) = nvs.as_ref().map(|n| sleep::save_counters(n, &counters)) {
        log::warn!("kept counters: {e}");
    }
    wifi::release(wifi);
    if let Err(e) = ota::mark_valid() {
        log::warn!("ota mark valid: {e}");
    }
    if let Some(Err(e)) = panel.as_mut().map(display::Panel::power_off) {
        log::warn!("panel power off: {e}");
    }
    match home.as_ref().map(|h| sleep::deep_sleep(h, wake_s)) {
        Some(Err(e)) => log::error!("deep sleep: {e}"),
        None => log::error!("deep sleep: no wake pin"),
        Some(Ok(())) => {}
    }
}

struct PaintCtx {
    boot: std::time::Instant,
    wake: Wake,
    /// UTC now, when the clock is valid.
    utc: Option<DateTime>,
    /// Kept counters; a paint updates them.
    counters: e1003_core::refresh_policy::RefreshCounters,
    offline: bool,
    /// Battery charge in percent; `None` when the read failed.
    battery: Option<u8>,
    /// Hash of the QR code on the panel; `None` when no code is shown.
    last_qr: Option<u64>,
    /// The corner dot is on the screen: touch is read and the idle time has not passed.
    dot: bool,
}

struct Shown<'a> {
    data: &'a Data,
    /// Unix time of the fetch.
    last_good: u64,
    /// Hash of the body.
    hash: u64,
}

fn boot_home<'a>(
    shown: &Shown<'a>,
    utc: DateTime,
    offline: bool,
    dot: bool,
    battery: Option<u8>,
) -> Home<'a> {
    Home::at_boot(
        shown.data,
        &BootView {
            utc,
            last_good: shown.last_good,
            offline,
            dot,
            battery,
        },
    )
}

fn paint(panel: &mut display::Panel, ctx: &mut PaintCtx, shown: Option<&Shown<'_>>) {
    let dot = ctx.dot;
    let ts = TimeSource::from_utc(ctx.utc);
    let kind = time_source::paint_kind(ts, shown.map(|s| s.data));
    let offline = OfflineView {
        utc: ctx.utc,
        offline: ctx.offline,
        dot,
        battery: ctx.battery,
    };
    let home = match kind {
        PaintKind::Calendar => {
            let s = shown.expect("calendar needs data");
            let utc = ctx.utc.expect("calendar needs valid time");
            Some(boot_home(s, utc, ctx.offline, dot, ctx.battery))
        }
        PaintKind::TimeNotSet | PaintKind::OfflineNoData => None,
    };
    let (hash, content, qr_hash) = match kind {
        PaintKind::Calendar => {
            let s = shown.expect("calendar needs data");
            let h = home.as_ref().expect("calendar home");
            (h.state_hash(s.hash), display::Content::home(h), h.qr_hash())
        }
        PaintKind::TimeNotSet | PaintKind::OfflineNoData => (
            offline.state_hash(),
            display::Content::offline(offline),
            None,
        ),
    };
    log::info!("paint: {}", paint_log(kind));
    if let Some(h) = home.as_ref() {
        let block = h.weather_block_log();
        log::info!(
            "weather block: {} ({} events)",
            block.mode.label(),
            block.timed
        );
    }
    let reason = if ctx.wake == Wake::PowerOn || ctx.counters.shown_hash.is_none() {
        RefreshReason::Boot
    } else {
        RefreshReason::Timer
    };
    let reason = qr_reason(&mut ctx.last_qr, qr_hash, reason);
    refresh_panel(panel, ctx, reason, hash, &content);
}

fn mark(boot: std::time::Instant) -> Option<u128> {
    Some(boot.elapsed().as_millis())
}

fn timed_paint(
    panel: &mut display::Panel,
    ctx: &mut PaintCtx,
    shown: Option<&Shown<'_>>,
    timing: &mut boot_log::BootTiming,
) {
    timing.paint = mark(ctx.boot);
    paint(panel, ctx, shown);
    timing.drawn = mark(ctx.boot);
}

fn refresh_panel(
    panel: &mut display::Panel,
    ctx: &mut PaintCtx,
    reason: RefreshReason,
    hash: u64,
    content: &display::Content<'_, '_>,
) {
    let input = display::RefreshInput {
        counters: ctx.counters,
        reason,
        now: local_time(ctx.utc),
        hash,
    };
    match panel.refresh(ctx.boot, &input, content) {
        Ok(next) => ctx.counters = next,
        Err(e) => log::error!("display refresh failed: {e}"),
    }
    log_stack("refresh");
}

#[allow(unsafe_code)]
fn stack_free() -> u32 {
    // SAFETY: a null handle selects the calling task. The call only reads its own TCB.
    unsafe { esp_idf_svc::sys::uxTaskGetStackHighWaterMark(std::ptr::null_mut()) }
}

fn log_stack(phase: &str) {
    let free = stack_free();
    let line = stack::headroom(phase, free);
    if stack::low(free) {
        log::warn!("{line}");
    } else {
        log::info!("{line}");
    }
}

struct Ui<'a> {
    rtc: Option<&'a mut rtc::Rtc>,
    touch: Option<touch::Touch>,
    /// Touch is ready after a good GT911 read (#319).
    touch_ready: TouchReady,
    /// The stopped Wi-Fi driver; restarted only for a fetch.
    wifi: Option<&'a mut wifi::Wifi>,
    /// NVS for a fetch; `None` when offline.
    nvs: Option<&'a EspDefaultNvsPartition>,
    panel: Option<&'a mut display::Panel>,
    /// The data on the screen.
    data: Option<Fetched>,
    /// The view after the first tap; `None` is the main screen.
    view: Option<ViewState>,
    paint: PaintCtx,
    flow: TouchFlow,
    highlight: Highlight,
    finger: Option<input::Point>,
    /// The "paid" button that is down: its rectangle and the mark of a finished hold.
    hold: Option<(Rect, Mark)>,
    /// The voice ask; `None` when NVS has no ask token.
    ask: Option<ask_flow::Kit>,
}

type ButtonPin = PinDriver<'static, esp_idf_svc::hal::gpio::Input>;

struct Repaint {
    reason: RefreshReason,
    /// The rectangles to refresh; `None` is the whole screen.
    rects: Option<Vec<Rect>>,
    /// The control drawn inverted in the final frame: only the "paid" button during its hold.
    press: Option<Rect>,
    /// The touched element: the tap feedback inverts it before the final frame (issue 335).
    feedback: Vec<Rect>,
    /// A payment status to set in the local data before the drawing.
    mark: Option<Mark>,
    /// The "paid" button that is down, and the status it sets when the hold is done.
    hold: Option<(Rect, Mark)>,
}

impl Repaint {
    fn full(reason: RefreshReason) -> Self {
        Self {
            reason,
            rects: None,
            press: None,
            feedback: Vec::new(),
            mark: None,
            hold: None,
        }
    }
}

fn home_of<'a>(
    data: &'a Fetched,
    view: Option<ViewState>,
    paint: &PaintCtx,
    utc: DateTime,
) -> Home<'a> {
    let mut home = boot_home(&data.shown(), utc, paint.offline, paint.dot, paint.battery);
    if let Some(view) = view {
        home.set_view(view);
    }
    home
}

/// The repaint of a tap (issue 335): the touched element is the feedback, and the final
/// frame shows it normal again (only a hold keeps the "paid" button inverted). `dot` adds
/// the corner dot square when the dot changes with this tap.
fn tap_repaint(
    home: &mut Home<'_>,
    highlight: &mut Highlight,
    tap: Tap,
    dot: bool,
) -> Option<Repaint> {
    let change = home.tap(tap.at)?;
    let mut rects = change.rects;
    rects.extend(change.first.iter().copied().chain(change.press));
    let (mark, hold) = match change.action {
        Action::Mark(mark) => (Some(mark), None),
        Action::Hold(mark) => (None, change.press.map(|press| (press, mark))),
        Action::None | Action::LeaveList => (None, None),
    };
    match hold {
        Some((press, _)) => rects.extend(highlight.press(press, tap.t_ms)),
        None => rects.extend(highlight.take()),
    }
    if dot {
        rects.push(e1003_core::layout::ACTIVITY_DOT);
    }
    let reason = match change.action {
        Action::LeaveList => RefreshReason::LeavePaymentList,
        _ => RefreshReason::ViewChange,
    };
    Some(Repaint {
        reason,
        rects: Some(rects),
        press: hold.map(|(press, _)| press),
        feedback: change.first,
        mark,
        hold,
    })
}

fn run_repaint(
    panel: Option<&mut display::Panel>,
    ctx: &mut PaintCtx,
    flow: &mut TouchFlow,
    home: &Home<'_>,
    data_hash: u64,
    repaint: &Repaint,
) {
    let Some(panel) = panel else {
        return;
    };
    let reason = qr_reason(&mut ctx.last_qr, home.qr_hash(), repaint.reason);
    let content = display::Content::home(home);
    let content = match &repaint.rects {
        Some(rects) => content
            .partial(repaint.press, rects.iter().copied().map(area).collect())
            .feedback(repaint.feedback.clone()),
        None => content,
    };
    let hash = press_hash(home.state_hash(data_hash), repaint.press);
    flow.refresh_started();
    refresh_panel(panel, ctx, reason, hash, &content);
}

impl Ui<'_> {
    /// UTC now from the RTC; the last good value when the RTC fails.
    fn utc_now(&mut self) -> Option<DateTime> {
        let fresh = self.rtc.as_deref_mut().map(rtc::Rtc::read);
        match fresh {
            Some(Ok(utc)) => self.paint.utc = Some(utc),
            Some(Err(e)) => log::warn!("rtc: {e}"),
            None => {}
        }
        self.paint.utc
    }

    /// Deep-sleep seconds: the rotation wake plan of the shown data at the RTC time (#331).
    /// No data: the default schedule. No valid time: [`power::WAKE_EVERY_S`].
    fn wake_s(&mut self) -> u64 {
        let Some(utc) = self.utc_now() else {
            return power::WAKE_EVERY_S;
        };
        let default = InfoSlotSchedule::default();
        let schedule = self
            .data
            .as_ref()
            .map_or(&default, |f| &f.data.info_slot_schedule);
        power::next_wake_s(local_time(Some(utc)), schedule)
    }

    /// Changes `home` with `edit`, then repaints and refreshes. Returns the tap that was kept
    /// during the refresh, when it is young enough.
    fn repaint_with(
        &mut self,
        edit: impl FnOnce(&mut Home<'_>, &mut Highlight) -> Option<Repaint>,
    ) -> Option<Tap> {
        let utc = self.utc_now()?;
        let data = self.data.as_ref()?;
        let mut home = home_of(data, self.view, &self.paint, utc);
        let repaint = edit(&mut home, &mut self.highlight)?;
        self.view = Some(home.view_state());
        let hold = home.hold;
        if let Some(mark) = repaint.mark {
            apply_mark(&mut self.data.as_mut()?.data, mark);
        }
        let data = self.data.as_ref()?;
        let mut home = home_of(data, self.view, &self.paint, utc);
        home.hold = hold;
        self.hold = repaint.hold;
        run_repaint(
            self.panel.as_deref_mut(),
            &mut self.paint,
            &mut self.flow,
            &home,
            data.hash,
            &repaint,
        );
        self.after_refresh()
    }

    /// One touch read while the refresh state is still busy keeps a finger that is down. Then
    /// the refresh is over, and the kept tap comes back when it is young enough.
    fn after_refresh(&mut self) -> Option<Tap> {
        let t = elapsed_t(self.paint.boot);
        let _ = self.read_touch(t);
        self.flow.refresh_done(t)
    }

    /// Handles a tap, and the taps that were kept during its refresh.
    fn handle(&mut self, tap: Tap) {
        let mut next = Some(tap);
        while let Some(tap) = next {
            log::info!("tap {},{}", tap.at.x, tap.at.y);
            let dot = self.tap_dot();
            let mut drawn = false;
            next = self.repaint_with(|home, highlight| {
                let repaint = tap_repaint(home, highlight, tap, dot);
                drawn = repaint.is_some();
                repaint
            });
            if dot && !drawn {
                // No repaint drew the dot: the idle loop draws it.
                self.paint.dot = !self.paint.dot;
            }
            if let Some((rect, mark)) = self.hold.take() {
                next = self.hold_paid(rect, mark, tap.t_ms).or(next);
            }
        }
    }

    /// Watches the finger on the "paid" button. The panel shows the progress once, at half
    /// of the hold time. When the finger stays for the hold time, the status changes in the
    /// local data. The device never executes a payment.
    fn hold_paid(&mut self, rect: Rect, mark: Mark, since: u32) -> Option<Tap> {
        let hold = Hold::start(since);
        let mut progress_shown = false;
        loop {
            FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
            let t = elapsed_t(self.paint.boot);
            let _ = self.read_touch(t);
            match hold.step(self.finger.is_some(), t) {
                HoldStep::Released => return None,
                HoldStep::Done => return self.finish_hold(mark),
                HoldStep::Waiting(percent) if percent >= 50 && !progress_shown => {
                    progress_shown = true;
                    let queued = self.show_progress(rect, percent);
                    if queued.is_some() {
                        return queued;
                    }
                }
                HoldStep::Waiting(_) => {}
            }
        }
    }

    /// Draws the hold ring at `percent` in the "paid" button.
    fn show_progress(&mut self, rect: Rect, percent: u8) -> Option<Tap> {
        self.repaint_with(|home, _| {
            home.hold = percent;
            Some(Repaint {
                reason: RefreshReason::Press,
                rects: Some(vec![rect]),
                ..Repaint::full(RefreshReason::Press)
            })
        })
    }

    fn finish_hold(&mut self, mark: Mark) -> Option<Tap> {
        self.repaint_with(|home, _| {
            let change = home.finish_hold(mark);
            Some(Repaint {
                reason: RefreshReason::ViewChange,
                rects: Some(change.rects),
                mark: Some(mark),
                ..Repaint::full(RefreshReason::ViewChange)
            })
        })
    }

    /// The pressed control goes back to normal (DU).
    fn restore(&mut self, rect: Rect) -> Option<Tap> {
        self.repaint_with(|_, _| {
            Some(Repaint {
                reason: RefreshReason::Press,
                rects: Some(vec![rect]),
                ..Repaint::full(RefreshReason::Press)
            })
        })
    }

    /// Draws or clears the corner dot with a partial refresh of its square. Returns the tap
    /// that was kept during the refresh.
    fn set_dot(&mut self, on: bool) -> Option<Tap> {
        if self.paint.dot == on {
            return None;
        }
        self.paint.dot = on;
        log::info!(
            "dot {} t_ms={}",
            if on { "on" } else { "off" },
            elapsed_ms(self.paint.boot)
        );
        self.repaint_with(|_, _| {
            Some(Repaint {
                rects: Some(vec![e1003_core::layout::ACTIVITY_DOT]),
                ..Repaint::full(RefreshReason::Press)
            })
        })
    }

    /// A tap is an input, so the dot follows touch ready at once. The tap draws it in its
    /// feedback update, not in a refresh of its own (issue 335). True when the dot changes.
    fn tap_dot(&mut self) -> bool {
        let on = self.touch_ready.is_ready();
        if self.paint.dot == on {
            return false;
        }
        self.paint.dot = on;
        let state = if on { "on" } else { "off" };
        log::info!("dot {state} t_ms={}", elapsed_ms(self.paint.boot));
        true
    }

    /// The dot follows `dot_on`; a tap kept during its refresh is handled.
    fn sync_dot(&mut self, last_input_ms: u64, now_ms: u64) {
        let on = dot_on(
            self.touch_ready.is_ready(),
            last_input_ms,
            now_ms,
            power::IDLE_S * 1000,
        );
        if let Some(tap) = self.set_dot(on) {
            self.handle(tap);
        }
    }

    /// The view returns to the main screen with a full refresh, without the dot.
    fn idle_return(&mut self) {
        if self.paint.dot {
            log::info!("dot off t_ms={}", elapsed_ms(self.paint.boot));
        }
        self.paint.dot = false;
        let _ = self.reset_and_repaint(RefreshReason::IdleReturn);
    }

    fn reset_and_repaint(&mut self, reason: RefreshReason) -> Option<Tap> {
        self.repaint_with(|home, highlight| {
            let log = home.slot.lower != e1003_core::slot::LowerWidgetView::Quote;
            home.reset_view();
            if log {
                log::info!(
                    "{}",
                    e1003_core::slot::lower_widget_log_line(
                        e1003_core::slot::LowerWidgetResetReason::Home,
                    )
                );
            }
            *highlight = Highlight::default();
            Some(Repaint::full(reason))
        })
    }

    /// The deferred anti-ghost full GC16 (issue 246) after `quiet_ms` with no input, so that
    /// no tap runs it. Returns the tap that was kept during the refresh. After an error the
    /// counters of the plan are kept too, so the loop does not try again at each poll. The
    /// refresh reads no touch, so the dot is cleared first (that partial can itself be the
    /// full); the loop draws it again.
    fn idle_full(&mut self, quiet_ms: u64) -> Option<Tap> {
        let plan = idle_full_plan(&self.paint.counters, quiet_ms);
        if plan.steps.is_empty() {
            return None;
        }
        if self.paint.dot {
            return self.set_dot(false).or_else(|| self.idle_full(quiet_ms));
        }
        let panel = self.panel.as_deref_mut()?;
        log::info!(
            "idle full: {} partials since the last full",
            self.paint.counters.partials
        );
        self.flow.refresh_started();
        self.paint.counters = panel
            .refresh_idle_full(self.paint.boot, &plan)
            .unwrap_or_else(|e| {
                log::error!("idle full refresh failed: {e}");
                plan.counters
            });
        log_stack("idle full");
        self.after_refresh()
    }

    /// One touch read. Returns a tap to handle now.
    fn read_touch(&mut self, t: u32) -> Option<Tap> {
        let (Some(touch), Some(rtc)) = (self.touch.as_mut(), self.rtc.as_deref_mut()) else {
            return None;
        };
        // HW 029 gives the axis order and flips; until then the raw frame is used.
        let mirror = Mirror::default();
        let reading = touch.read(rtc.bus());
        let ok = reading.is_ok();
        match reading {
            Ok(touch::Reading::NoData) => {}
            Ok(touch::Reading::Up) => self.finger = None,
            Ok(touch::Reading::Down(x, y)) => self.finger = mirror.map(x, y),
            Err(e) => log::warn!("touch: {e}"),
        }
        if let Some(ready) = self.touch_ready.read(ok) {
            let state = if ready { "ready" } else { "lost" };
            log::info!("touch {state} t_ms={}", elapsed_ms(self.paint.boot));
        }
        self.flow.read(self.finger, t)
    }

    /// One voice ask on a right-button press (VA-F2), then the calendar with a full GC16
    /// (VA-F12). The close starts no other action (VA-F10).
    fn voice_ask(&mut self, home: Option<&sleep::HomeButton>, others: [Option<&ButtonPin>; 2]) {
        let Some(kit) = self.ask.as_mut() else {
            return;
        };
        let boot = self.paint.boot;
        ask_flow::log_press(boot);
        self.paint.dot = false;
        let (touch, rtc) = (&mut self.touch, &mut self.rtc);
        let mut edges = [ButtonEdge::default(); 2];
        let mut other = || {
            let t = elapsed_t(boot);
            let pressed = edges
                .iter_mut()
                .zip(others)
                .fold(false, |any, (edge, pin)| {
                    edge.read(pin.is_some_and(PinDriver::is_low), t) | any
                });
            let touched = match (touch.as_mut(), rtc.as_deref_mut()) {
                (Some(touch), Some(rtc)) => {
                    matches!(touch.read(rtc.bus()), Ok(touch::Reading::Down(..)))
                }
                _ => false,
            };
            if pressed {
                Some(AskInput::OtherPress)
            } else {
                touched.then_some(AskInput::Touch)
            }
        };
        let mut io = ask_flow::Io {
            boot,
            panel: self.panel.as_deref_mut(),
            counters: &mut self.paint.counters,
            button: home,
            other: &mut other,
        };
        let station = self.wifi.as_deref_mut();
        let _ = ask_flow::run(kit, &mut io, move || {
            station.and_then(|w| wifi::ready_for_fetch(w).ok().map(|()| w))
        });
        while others.iter().any(|pin| pin.is_some_and(PinDriver::is_low)) {
            FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
        }
        self.finger = None;
        self.flow = TouchFlow::default();
        if let Some(tap) = self.repaint_with(|_, _| Some(Repaint::full(RefreshReason::IdleReturn)))
        {
            self.handle(tap);
        }
    }

    /// Runs a button action: fetch the month, force an OTA check, or Home (today then fetch).
    fn button(&mut self, action: ButtonAction) {
        log::info!("action {action:?}");
        if let Some(tap) = self.set_dot(false) {
            self.handle(tap);
        }
        if action == ButtonAction::ForceOta {
            self.force_ota();
            return;
        }
        let offline_before = self.paint.offline;
        let fetched = self.fetch();
        let new_data = fetched.is_some();
        if let Some(data) = fetched {
            self.paint.offline = false;
            self.data = Some(data);
            if let Some(w) = self.wifi.as_deref_mut() {
                wifi::halt(w);
            }
            if let Some(mut view) = self.view.take() {
                let _ = view
                    .slot
                    .reset_lower_to_quote(e1003_core::slot::LowerWidgetResetReason::Tap);
                self.view = Some(view);
            }
        }
        let reset = action == ButtonAction::TodayAndFetch;
        let went_offline = !offline_before && self.paint.offline;
        let queued = if new_data {
            if reset {
                self.reset_and_repaint(RefreshReason::NewData)
            } else {
                self.repaint_with(|_, _| Some(Repaint::full(RefreshReason::NewData)))
            }
        } else if reset {
            self.reset_and_repaint(RefreshReason::IdleReturn)
        } else if went_offline {
            self.repaint_with(|_, _| Some(Repaint::full(RefreshReason::IdleReturn)))
        } else {
            None
        };
        if let Some(tap) = queued {
            self.handle(tap);
        }
    }

    /// Long Refresh press: forced OTA check (issue 139).
    fn force_ota(&mut self) {
        log::info!("force ota: long refresh press");
        let Some(nvs) = self.nvs else {
            log::info!("force ota: no nvs");
            return;
        };
        let Some(utc) = self.utc_now() else {
            log::warn!("force ota: no clock");
            return;
        };
        let today = clock::to_local(utc).date;
        boot_ota(self.wifi.as_deref_mut(), nvs, today, true);
    }

    /// GETs the month now when the device is online.
    fn fetch(&mut self) -> Option<Fetched> {
        let Some(nvs) = self.nvs else {
            log::info!("offline: no fetch");
            return None;
        };
        let Some(utc) = self.utc_now() else {
            log::warn!("no clock: no fetch");
            return None;
        };
        if let Some(w) = self.wifi.as_deref_mut()
            && let Err(e) = wifi::ready_for_fetch(w)
        {
            log::warn!("{e}");
            if matches!(e, wifi_ready::ReadyError::Timeout) {
                self.paint.offline = true;
            }
            return None;
        }
        fetch_month(Some(nvs), utc)
            .inspect_err(|e| log::warn!("fetch: {e}"))
            .ok()
            .map(|(f, _http_date)| f)
    }
}

fn elapsed_t(boot: std::time::Instant) -> u32 {
    u32::try_from(elapsed_ms(boot)).unwrap_or(u32::MAX)
}

fn idle(
    ui: &mut Ui<'_>,
    home: Option<&sleep::HomeButton>,
    refresh: Gpio3<'static>,
    third: Gpio5<'static>,
    last_input_ms: u64,
) {
    let refresh = PinDriver::input(refresh, Pull::Up)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_REFRESH))
        .ok();
    let third = PinDriver::input(third, Pull::Up)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_THIRD))
        .ok();
    let mut refresh_hold = RefreshHold::default();
    let mut edges = [ButtonEdge::default(); 2];
    let mut last_input = last_input_ms;
    loop {
        let now = elapsed_ms(ui.paint.boot);
        if power::sleep_due(last_input, now) {
            ui.idle_return();
            return;
        }
        ui.sync_dot(last_input, now);
        let t = u32::try_from(now).unwrap_or(u32::MAX);
        if let Some(action) = refresh_hold.read(refresh.as_ref().is_some_and(PinDriver::is_low), t)
        {
            last_input = now;
            ui.button(action);
        }
        let lows = [
            home.is_some_and(PinDriver::is_low),
            third.as_ref().is_some_and(PinDriver::is_low),
        ];
        let buttons = [input::Button::Home, input::Button::Third];
        for ((edge, low), button) in edges.iter_mut().zip(lows).zip(buttons) {
            if edge.read(low, t) {
                last_input = now;
                if button == input::Button::Home && ui.ask.is_some() {
                    ui.voice_ask(home, [refresh.as_ref(), third.as_ref()]);
                    last_input = elapsed_ms(ui.paint.boot);
                } else if let Some(action) = input::button_action(button) {
                    ui.button(action);
                }
            }
        }
        if let Some(tap) = ui.read_touch(t) {
            last_input = now;
            ui.handle(tap);
        }
        if let Some(tap) = ui.highlight.tick(t).and_then(|rect| ui.restore(rect)) {
            last_input = elapsed_ms(ui.paint.boot);
            ui.handle(tap);
        }
        if let Some(tap) = ui.idle_full(elapsed_ms(ui.paint.boot).saturating_sub(last_input)) {
            last_input = elapsed_ms(ui.paint.boot);
            ui.handle(tap);
        }
        FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
    }
}

fn boot_ota(
    wifi: Option<&mut wifi::Wifi>,
    nvs: &EspDefaultNvsPartition,
    today: Date,
    forced: bool,
) {
    if !ota::due(nvs, today, forced) {
        return;
    }
    let Some(w) = wifi else {
        return;
    };
    match wifi::resume_online(w) {
        Ok(()) => run_ota(nvs, today),
        Err(e) => log::warn!("ota wifi: {e}"),
    }
    wifi::halt(w);
}

fn run_ota(nvs: &EspDefaultNvsPartition, today: Date) {
    let result = ota::pull(nvs);
    if let Err(e) = ota::set_checked(nvs, today) {
        log::warn!("ota last check: {e}");
    }
    match result {
        Ok(ota::Pulled::UpToDate) => log::info!("ota: up to date"),
        Ok(ota::Pulled::Ready(v)) => {
            log::info!("ota: {}.{}.{} ready, reboot", v.0, v.1, v.2);
            esp_idf_svc::hal::reset::restart();
        }
        Err(e) => log::warn!("ota: {e}"),
    }
}

fn local_time(utc: Option<DateTime>) -> LocalTime {
    utc.map(clock::to_local).map_or(
        LocalTime {
            date: Date {
                year: 2000,
                month: 1,
                day: 1,
            },
            hour: 0,
            minute: 0,
        },
        |t| LocalTime {
            date: t.date,
            hour: t.time.hour,
            minute: t.time.minute,
        },
    )
}

fn elapsed_ms(boot: std::time::Instant) -> u64 {
    u64::try_from(boot.elapsed().as_millis()).unwrap_or(u64::MAX)
}

struct Fetched {
    data: Data,
    last_good: u64,
    hash: u64,
}

impl Fetched {
    fn shown(&self) -> Shown<'_> {
        Shown {
            data: &self.data,
            last_good: self.last_good,
            hash: self.hash,
        }
    }

    fn with_last_good(self, last_good: u64) -> Self {
        Self { last_good, ..self }
    }
}

fn fetch_month(
    nvs: Option<&EspDefaultNvsPartition>,
    utc: DateTime,
) -> Result<(Fetched, Option<DateTime>), FetchError> {
    let Some(url) = nvs.and_then(server_url) else {
        log::warn!("fetch: no valid {} in NVS", wifi_config::KEY_SERVER_URL);
        return Err(FetchError::Net(fetch::NetError::Connect));
    };
    let local = clock::to_local(utc);
    let month = local.date.month();
    let fetch_hour = local.time.hour;
    let got = fetch::fetch(&mut http::EspGet, &url, month, fetch_hour)
        .inspect_err(|e| log::warn!("fetch {}: {e}", fetch::month_text(month)))?;
    log::info!(
        "fetch {}: {} events, {} B",
        fetch::month_text(month),
        got.data.events.len(),
        got.body.len()
    );
    log::info!(
        "{}",
        e1003_core::dress::dress_fetch_log(e1003_core::dress::dress_source(
            got.data.dress.as_ref(),
            local.date,
            &got.data.weather_hourly,
            local.time,
            got.data.weather_now,
        ))
    );
    let last_good = clock::to_unix(utc);
    let entry = fetch::encode_cache(month, last_good, &got.body);
    match cache::Cache::open().and_then(|c| c.save(&entry)) {
        Ok(()) => log::info!("cache saved"),
        Err(e) => log::warn!("cache: {e}"),
    }
    Ok((
        Fetched {
            data: got.data,
            last_good,
            hash: fnv1a(&got.body),
        },
        got.http_date,
    ))
}

struct CacheRead {
    info: CacheInfo,
    hash: u64,
    data: Data,
}

impl CacheRead {
    fn shown(&self) -> Shown<'_> {
        Shown {
            data: &self.data,
            last_good: self.info.last_good,
            hash: self.hash,
        }
    }

    fn into_fetched(self) -> Fetched {
        Fetched {
            data: self.data,
            last_good: self.info.last_good,
            hash: self.hash,
        }
    }
}

fn read_cache() -> Option<CacheRead> {
    let bytes = match cache::Cache::open().and_then(|c| c.load()) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            log::info!("cache: empty");
            return None;
        }
        Err(e) => {
            log::warn!("cache: {e}");
            return None;
        }
    };
    let c = fetch::decode_cache(&bytes)
        .inspect_err(|e| log::warn!("cache: {e:?}"))
        .ok()?;
    let data = e1003_core::contract::parse_cached_body(c.body, c.last_good)
        .inspect_err(|e| log::warn!("cache: parse {e:?}"))
        .ok();
    log::info!(
        "cache: {} from {}, {} B, valid {}",
        fetch::month_text(c.month),
        c.last_good,
        c.body.len(),
        data.is_some()
    );
    data.map(|data| CacheRead {
        info: CacheInfo {
            month: c.month,
            last_good: c.last_good,
        },
        hash: fnv1a(c.body),
        data,
    })
}

fn server_url(nvs: &EspDefaultNvsPartition) -> Option<String> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), wifi_config::NAMESPACE, false).ok()?;
    let mut buf = [0u8; wifi_config::MAX_SERVER_URL + 1];
    let url = store
        .get_str(wifi_config::KEY_SERVER_URL, &mut buf)
        .ok()??;
    wifi_config::server_url_ok(url).then(|| url.to_owned())
}

fn boot_rtc_result(
    read: &Result<DateTime, Box<dyn std::error::Error>>,
) -> Result<DateTime, RtcError> {
    match read {
        Ok(utc) => Ok(*utc),
        Err(e) => Err(e
            .downcast_ref::<RtcError>()
            .copied()
            .unwrap_or(RtcError::BadValue)),
    }
}

fn boot_rtc_time(read: Option<&Result<DateTime, Box<dyn std::error::Error>>>) -> TimeSource {
    let Some(read) = read else {
        return TimeSource::unset();
    };
    let mapped = boot_rtc_result(read);
    match mapped {
        Err(RtcError::LowVoltage) => {
            log::warn!("rtc: {}", RtcError::LowVoltage);
            log::info!("time unknown");
        }
        Err(e) => log::warn!("rtc: {e}"),
        Ok(_) => {}
    }
    TimeSource::from_rtc(mapped)
}

fn wait_apply_sntp(
    ts: TimeSource,
    sntp: Option<&rtc::SntpStarted>,
    timeout_s: u64,
    rtc: Option<&mut rtc::Rtc>,
) -> TimeSource {
    let Some(handle) = sntp else {
        return ts;
    };
    match rtc::sntp_wait(handle, std::time::Duration::from_secs(timeout_s)) {
        Some(utc) => apply_sntp_time(ts, Some(utc), rtc),
        None => ts,
    }
}

fn apply_sntp_time(
    ts: TimeSource,
    sntp: Option<DateTime>,
    rtc: Option<&mut rtc::Rtc>,
) -> TimeSource {
    let (ts, write_rtc) = ts.apply_sntp(sntp);
    match (sntp, ts.utc()) {
        (Some(_), Some(utc)) => log::info!("sntp local {}", stamp(clock::to_local(utc))),
        (None, Some(_)) => {}
        _ => log::warn!("sntp: no sync"),
    }
    if write_rtc {
        match rtc.and_then(|r| ts.utc().map(|u| r.write(u))) {
            Some(Ok(())) => log::info!("rtc set from sntp, VL cleared"),
            Some(Err(e)) => log::error!("rtc write: {e}"),
            None => {}
        }
    }
    ts
}

fn paint_log(kind: PaintKind) -> &'static str {
    match kind {
        PaintKind::Calendar => "home screen",
        PaintKind::TimeNotSet => "time not set",
        PaintKind::OfflineNoData => "offline screen",
    }
}

fn stamp(t: DateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.date.year, t.date.month, t.date.day, t.time.hour, t.time.minute, t.second
    )
}

#[rustfmt::skip]
#[cfg(feature = "mic-test")]
mod mic_test;
