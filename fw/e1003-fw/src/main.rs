//! Firmware entry point. Issue 018: boot, bring up the display, show the grey bars.
//! Issue 019: start Wi-Fi with the credentials from NVS; offline mode when that fails.
//! Issue 020: read the RTC at boot; after Wi-Fi, SNTP sets the RTC.
//! Issue 021: GET the month data, parse it and keep the body in the cache.
//! Issue 022: boot plan from the cache and the kept counters; idle 120 s, then deep sleep.
//! Issue 024: the panel refresh follows the core refresh plan; the counters are kept.
//! Feature `test-pattern`: boot draws only the grey bars (see `test_pattern`).
//! Issue 023: buttons and GT911 touch in the idle loop; idle counts from the last input.
//! Issue 025: OTA pull once per day; the running slot is marked valid after one good cycle.
#![forbid(unsafe_code)]

mod banner;
mod boot_log;
mod bsp;
mod cache;
mod display;
mod http;
mod ota;
mod refresh;
mod rtc;
mod sleep;
mod test_pattern;
mod touch;
mod wifi;
mod wifi_config;

use e1003_core::clock::{self, DateTime};
use e1003_core::contract::Date;
use e1003_core::fetch::{self, FetchError};
use e1003_core::input::{self, ButtonAction, ButtonEdge, Mirror, RouteInput, TouchFlow};
use e1003_core::month_grid::MonthGridView;
use e1003_core::power::{self, BootAction, BootInput, CacheInfo, Wake};
use e1003_core::refresh_policy::{LocalTime, RefreshReason};
use e1003_core::status::{AppState, StatusInput, fnv1a, state_hash, status_icons, wifi_bars};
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
            env!("CARGO_PKG_VERSION"),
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
    let mut rtc = rtc::Rtc::new(p.i2c0, pins.gpio19, pins.gpio20)
        .inspect_err(|e| log::error!("i2c: {e}"))
        .ok();
    let boot_time = rtc.as_mut().map(rtc::Rtc::read);
    match &boot_time {
        Some(Ok(utc)) => log::info!("rtc local {}", stamp(clock::to_local(*utc))),
        Some(Err(e)) => log::warn!("rtc: {e}"),
        None => {}
    }
    let wake = sleep::wake_cause();
    let nvs = EspDefaultNvsPartition::take()
        .inspect_err(|e| log::error!("nvs: {e}"))
        .ok();
    let mut counters = nvs.as_ref().map(sleep::load_counters).unwrap_or_default();
    let utc_boot = boot_time.as_ref().and_then(|t| t.as_ref().ok()).copied();
    let today = utc_boot.map(|t| clock::to_local(t).date);
    let cached = if clock::cache_usable(utc_boot.ok_or(clock::RtcError::NotSet)) {
        read_cache()
    } else {
        None
    };
    let state_hash = match (today, cached) {
        (Some(today), Some((_, data_hash))) => state_hash(&AppState {
            month: today.month(),
            today,
            selected: today,
            page: 0,
            data_hash,
            icons: status_icons(StatusInput::default()),
            battery: None,
        }),
        _ => 0,
    };
    let plan = power::boot_plan(&BootInput {
        wake,
        today,
        now: utc_boot.map_or(0, clock::to_unix),
        cache: cached.map(|(info, _)| info),
        state_hash,
        counters,
    });
    log::info!("wake {wake:?}, boot plan {plan:?}");
    // Until the screen issues draw the calendar, the panel shows the grey bars. The plan only
    // decides if the panel is touched at all.
    let refresh_input = display::RefreshInput {
        counters,
        reason: if wake == Wake::PowerOn || counters.shown_hash.is_none() {
            RefreshReason::Boot
        } else {
            RefreshReason::Timer
        },
        now: local_time(utc_boot),
        hash: if state_hash == 0 {
            fnv1a(b"grey bars")
        } else {
            state_hash
        },
    };
    let _power_off = if plan == BootAction::TouchOnly {
        None
    } else {
        match display::bring_up(boot, p.spi2, display_pins, &refresh_input) {
            Ok((power_off, next)) => {
                counters = next;
                Some(power_off)
            }
            Err(e) => {
                log::error!("display bring-up failed: {e}");
                None
            }
        }
    };
    let (outcome, wifi) = match (EspSystemEventLoop::take(), nvs.clone()) {
        (Ok(sysloop), Some(nvs)) => wifi::connect(p.modem, sysloop, nvs),
        _ => (wifi_config::Outcome::Failed, None),
    };
    log::info!("{outcome}");
    let mut offline = outcome.offline();
    let mut now = boot_time.and_then(Result::ok);
    if !offline {
        now = sync_clock(rtc.as_mut()).or(now);
    }
    if !offline && let Some(utc) = now {
        offline = fetch_month(nvs.as_ref(), utc).is_err_and(|e| e.offline());
    }
    if !offline && let (Some(nvs), Some(utc)) = (nvs.as_ref(), now) {
        // No input handling yet (issue 023), so no long press: only the daily check.
        check_ota(nvs, clock::to_local(utc).date, false);
    }
    let icons = status_icons(StatusInput {
        offline,
        ..StatusInput::default()
    });
    let bars = outcome.rssi().map_or(0, wifi_bars);
    log::info!("status: offline {}, wifi bars {bars}", icons.offline);

    if let Some(Err(e)) = nvs.as_ref().map(|n| sleep::save_counters(n, &counters)) {
        log::warn!("kept counters: {e}");
    }
    let home = sleep::home_button(pins.gpio4)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_HOME))
        .ok();
    let touch = touch::Touch::new(pins.gpio48, pins.gpio2)
        .inspect_err(|e| log::error!("touch: {e}"))
        .ok();
    idle(
        &mut Idle {
            boot,
            rtc: rtc.as_mut(),
            home: home.as_ref(),
            touch,
            nvs: nvs.as_ref().filter(|_| !offline),
            today,
        },
        pins.gpio3,
        pins.gpio5,
    );
    drop(wifi);
    // One good cycle done: keep this image (rollback, ADR 0007).
    if let Err(e) = ota::mark_valid() {
        log::warn!("ota mark valid: {e}");
    }
    match home.as_ref().map(sleep::deep_sleep) {
        Some(Err(e)) => log::error!("deep sleep: {e}"),
        None => log::error!("deep sleep: no wake pin"),
        Some(Ok(())) => {}
    }
}

/// What the idle loop uses.
struct Idle<'a> {
    boot: std::time::Instant,
    rtc: Option<&'a mut rtc::Rtc>,
    home: Option<&'a sleep::HomeButton>,
    touch: Option<touch::Touch>,
    /// NVS for a fetch; `None` when offline.
    nvs: Option<&'a EspDefaultNvsPartition>,
    today: Option<Date>,
}

/// Polls the buttons and the touch panel until [`power::sleep_due`]. Every input restarts the
/// idle time. Until the screens are drawn (issues 013 to 016), a tap is only routed and logged;
/// the inverted target (3 s) needs those screens too.
fn idle(ctx: &mut Idle<'_>, refresh: Gpio3<'static>, third: Gpio5<'static>) {
    let refresh = PinDriver::input(refresh, Pull::Up)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_REFRESH))
        .ok();
    let third = PinDriver::input(third, Pull::Up)
        .inspect_err(|e| log::error!("gpio{}: {e}", bsp::BUTTON_THIRD))
        .ok();
    let mut edges = [ButtonEdge::default(); 3];
    let mut flow = TouchFlow::default();
    let mut finger = None;
    // HW 029 gives the axis order and flips; until then the raw frame is used.
    let mirror = Mirror::default();
    let mut last_input = 0;
    loop {
        let now = elapsed_ms(ctx.boot);
        if power::sleep_due(last_input, now) {
            return;
        }
        let t = u32::try_from(now).unwrap_or(u32::MAX);
        let lows = [
            refresh.as_ref().is_some_and(PinDriver::is_low),
            ctx.home.is_some_and(PinDriver::is_low),
            third.as_ref().is_some_and(PinDriver::is_low),
        ];
        let buttons = [
            input::Button::Refresh,
            input::Button::Home,
            input::Button::Third,
        ];
        for ((edge, low), button) in edges.iter_mut().zip(lows).zip(buttons) {
            if edge.read(low, t) {
                last_input = now;
                log::info!("button {button:?}");
                if let Some(action) = input::button_action(button) {
                    run_action(ctx, action);
                }
            }
        }
        if let (Some(touch), Some(rtc)) = (ctx.touch.as_mut(), ctx.rtc.as_deref_mut()) {
            match touch.read(rtc.bus()) {
                Ok(touch::Reading::NoData) => {}
                Ok(touch::Reading::Up) => finger = None,
                Ok(touch::Reading::Down(x, y)) => finger = mirror.map(x, y),
                Err(e) => log::warn!("touch: {e}"),
            }
            if let Some(tap) = flow.read(finger, t) {
                last_input = now;
                let target = ctx.today.and_then(|today| {
                    let route = RouteInput {
                        grid: MonthGridView::new(today.month(), today, today),
                        page: 0,
                        pages: 1,
                    };
                    input::route(&route, tap.at)
                });
                log::info!("tap {},{} -> {target:?}", tap.at.x, tap.at.y);
            }
        }
        FreeRtos::delay_ms(bsp::INPUT_POLL_MS);
    }
}

/// Runs a button action. The view reset of [`ButtonAction::TodayAndFetch`] waits for the
/// screens; both actions fetch now when online.
fn run_action(ctx: &mut Idle<'_>, action: ButtonAction) {
    log::info!("action {action:?}");
    let Some(nvs) = ctx.nvs else {
        log::info!("offline: no fetch");
        return;
    };
    match ctx.rtc.as_deref_mut().map(rtc::Rtc::read) {
        Some(Ok(utc)) => {
            if let Err(e) = fetch_month(Some(nvs), utc) {
                log::warn!("fetch: {e}");
            }
        }
        Some(Err(e)) => log::warn!("rtc: {e}"),
        None => log::warn!("no rtc: no fetch"),
    }
}

/// OTA check when it is due. Reboots into the new image when one is ready.
fn check_ota(nvs: &EspDefaultNvsPartition, today: Date, long_press: bool) {
    if !ota::due(nvs, today, long_press) {
        return;
    }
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

/// Local time for the refresh plan. Without a valid clock: 2000-01-01 00:00, so the daily
/// INIT rule waits for a real time.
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

/// GETs the data of the local month of `utc`, and saves the body in the cache when it is valid.
fn fetch_month(nvs: Option<&EspDefaultNvsPartition>, utc: DateTime) -> Result<(), FetchError> {
    let Some(url) = nvs.and_then(server_url) else {
        log::warn!("fetch: no valid {} in NVS", wifi_config::KEY_SERVER_URL);
        return Err(FetchError::Net(fetch::NetError::Connect));
    };
    let month = clock::to_local(utc).date.month();
    let (data, body) = fetch::fetch(&mut http::EspGet, &url, month)
        .inspect_err(|e| log::warn!("fetch {}: {e}", fetch::month_text(month)))?;
    log::info!(
        "fetch {}: {} events, {} B",
        fetch::month_text(month),
        data.events.len(),
        body.len()
    );
    let entry = fetch::encode_cache(month, clock::to_unix(utc), &body);
    match cache::Cache::open().and_then(|c| c.save(&entry)) {
        Ok(()) => log::info!("cache saved"),
        Err(e) => log::warn!("cache: {e}"),
    }
    Ok(())
}

/// The cache header and the hash of its body, when the cache holds valid data.
fn read_cache() -> Option<(CacheInfo, u64)> {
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
    let valid = e1003_core::contract::parse(c.body).is_ok();
    log::info!(
        "cache: {} from {}, {} B, valid {valid}",
        fetch::month_text(c.month),
        c.last_good,
        c.body.len()
    );
    valid.then(|| {
        (
            CacheInfo {
                month: c.month,
                last_good: c.last_good,
            },
            fnv1a(c.body),
        )
    })
}

/// The server base URL from NVS, when it is set and valid.
fn server_url(nvs: &EspDefaultNvsPartition) -> Option<String> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), wifi_config::NAMESPACE, false).ok()?;
    let mut buf = [0u8; wifi_config::MAX_SERVER_URL + 1];
    let url = store
        .get_str(wifi_config::KEY_SERVER_URL, &mut buf)
        .ok()??;
    wifi_config::server_url_ok(url).then(|| url.to_owned())
}

/// SNTP time into the RTC. Returns UTC now when SNTP worked.
fn sync_clock(rtc: Option<&mut rtc::Rtc>) -> Option<DateTime> {
    let Some(utc) = rtc::sntp_now(std::time::Duration::from_secs(bsp::SNTP_TIMEOUT_S)) else {
        log::warn!("sntp: no sync");
        return None;
    };
    log::info!("sntp local {}", stamp(clock::to_local(utc)));
    if let Some(Err(e)) = rtc.map(|r| r.write(utc)) {
        log::error!("rtc write: {e}");
    }
    Some(utc)
}

/// `YYYY-MM-DD HH:MM:SS`.
fn stamp(t: DateTime) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.date.year, t.date.month, t.date.day, t.time.hour, t.time.minute, t.second
    )
}
