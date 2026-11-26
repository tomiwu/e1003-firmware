use std::error::Error;
use std::time::Instant;

use e1003_core::framebuffer::{Area, FrameBuffer, Frames, damage_in_all};
use e1003_core::home::{DrawPart, Home, feedback_areas, invert};
use e1003_core::layout::Rect;
use e1003_core::offline_screen::{self, OfflineView};
use e1003_core::panel_session::{PanelStart, panel_start};
use e1003_core::refresh_policy::{
    LocalTime, RefreshCounters, RefreshPlan, RefreshReason, Step, feedback_steps, refresh_plan,
    tap_plan,
};
use esp_idf_svc::hal::delay::{Delay, FreeRtos};
use esp_idf_svc::hal::gpio::{
    AnyOutputPin, Gpio7, Gpio8, Gpio9, Gpio10, Gpio11, Gpio12, Gpio13, Gpio21, Input, Output,
    PinDriver, Pull,
};
use esp_idf_svc::hal::reset::ResetReason;
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SPI2, SpiDeviceDriver, SpiDriver};
use esp_idf_svc::hal::units::Hertz;
use it8951_driver::driver::It8951;
use it8951_driver::split_bus::SplitBus;
use it8951_driver::transport::Transport;
use it8951_driver::up1sr::Up1srStart;
use it8951_driver::vcom::BOARD_VCOM_MV;

use crate::{boot_log, bsp, mode_table, refresh};

pub type BootResult<T> = Result<T, Box<dyn Error>>;
type Device<'a> = SpiDeviceDriver<'a, &'a SpiDriver<'a>>;
/// Reads and one-word writes on the read clock, pixel chunks on the data clock (issue 268).
pub type Bus<'a> = SplitBus<Device<'a>, Device<'a>>;
pub type Driver<'a, 'd> = It8951<Bus<'a>, PinDriver<'d, Output>, PinDriver<'d, Input>, Delay>;
type SpiSession<'d> = (
    SpiDriver<'d>,
    PinDriver<'d, Output>,
    PinDriver<'d, Input>,
    PinDriver<'d, Output>,
);

const YIELD_THRESHOLD_US: u32 = 1000;

fn yielding_delay() -> Delay {
    Delay::new(YIELD_THRESHOLD_US)
}

fn log_phase(boot: Instant, name: &str) {
    log::info!("{}", boot_log::phase(name, boot.elapsed().as_millis()));
}

fn device<'a>(spi: &'a SpiDriver<'a>, hz: u32) -> BootResult<Device<'a>> {
    let config = Config::new().baudrate(Hertz(hz));
    Ok(SpiDeviceDriver::new(spi, AnyOutputPin::none(), &config)?)
}

fn bus<'a>(spi: &'a SpiDriver<'a>, read_hz: u32, write_hz: u32) -> BootResult<Bus<'a>> {
    Ok(SplitBus::new(device(spi, read_hz)?, device(spi, write_hz)?))
}

#[derive(Debug, Clone, Copy)]
struct Controller {
    /// Image buffer address from the device information.
    img_addr: u32,
    /// `UP1SR+2` value that each load writes (issue 268).
    up1sr_high: u16,
}

fn power_cycle(
    ite_en: &mut PinDriver<'static, Output>,
    panel_en: &mut PinDriver<'static, Output>,
    boot: Instant,
) -> BootResult<()> {
    ite_en.set_low()?;
    panel_en.set_low()?;
    FreeRtos::delay_ms(bsp::POWER_OFF_MS);
    panel_en.set_high()?;
    ite_en.set_high()?;
    FreeRtos::delay_ms(bsp::POWER_ON_MS);
    log_phase(boot, "power on");
    Ok(())
}

/// The GPIOs of the display path (pin numbers in `bsp`).
pub struct DisplayPins {
    /// SPI2 clock.
    pub sclk: Gpio7<'static>,
    /// SPI2 MISO.
    pub miso: Gpio8<'static>,
    /// SPI2 MOSI.
    pub mosi: Gpio9<'static>,
    /// IT8951 chip select.
    pub cs: Gpio10<'static>,
    /// Panel power enable.
    pub panel_en: Gpio11<'static>,
    /// IT8951 reset.
    pub rst: Gpio12<'static>,
    /// IT8951 HRDY.
    pub hrdy: Gpio13<'static>,
    /// IT8951 power enable.
    pub ite_en: Gpio21<'static>,
}

/// What the refresh plan needs from the caller.
pub struct RefreshInput {
    /// Kept counters.
    pub counters: RefreshCounters,
    /// Why the frame is drawn.
    pub reason: RefreshReason,
    /// Local time.
    pub now: LocalTime,
    /// State hash of the new frame.
    pub hash: u64,
}

/// What the frame shows and which areas the refresh covers.
pub struct Content<'a, 'h> {
    /// The home screen.
    home: Option<&'a Home<'h>>,
    /// The offline screen when there is no data.
    offline: Option<OfflineView>,
    /// A pressed control, drawn inverted.
    press: Option<Rect>,
    /// The areas to refresh; `None` takes the difference of the two frames.
    damage: Option<Vec<Area>>,
    /// The touched element: the tap feedback inverts it before the final frame (issue 335).
    feedback: Vec<Rect>,
}

impl<'a, 'h> Content<'a, 'h> {
    /// The grey bars (test-pattern build only).
    #[must_use]
    pub fn bars() -> Self {
        Self {
            home: None,
            offline: None,
            press: None,
            damage: None,
            feedback: Vec::new(),
        }
    }

    /// The offline screen for the default build.
    #[must_use]
    pub fn offline(view: OfflineView) -> Self {
        Self {
            home: None,
            offline: Some(view),
            press: None,
            damage: None,
            feedback: Vec::new(),
        }
    }

    /// The whole home screen.
    #[must_use]
    pub fn home(home: &'a Home<'h>) -> Self {
        Self {
            home: Some(home),
            offline: None,
            press: None,
            damage: None,
            feedback: Vec::new(),
        }
    }

    /// Limits the refresh to `damage`, and draws `press` inverted.
    #[must_use]
    pub fn partial(mut self, press: Option<Rect>, damage: Vec<Area>) -> Self {
        self.press = press;
        self.damage = Some(damage);
        self
    }

    /// The touched element of the tap (issue 335).
    #[must_use]
    pub fn feedback(mut self, feedback: Vec<Rect>) -> Self {
        self.feedback = feedback;
        self
    }
}

/// The display peripherals. The panel power enables stay in the struct between refreshes: a
/// dropped `PinDriver` resets the pin, and an enable must not float on. The other pins and
/// SPI2 are lent to each refresh.
pub struct Panel {
    spi2: SPI2<'static>,
    sclk: Gpio7<'static>,
    miso: Gpio8<'static>,
    mosi: Gpio9<'static>,
    cs: Gpio10<'static>,
    rst: Gpio12<'static>,
    hrdy: Gpio13<'static>,
    panel_en: PinDriver<'static, Output>,
    ite_en: PinDriver<'static, Output>,
    frames: Frames<Box<[u8]>>,
    controller: Option<Controller>,
    controller_started: bool,
}

impl Panel {
    /// Takes the peripherals. The power is off until a refresh.
    ///
    /// # Errors
    /// A pin error.
    pub fn new(spi2: SPI2<'static>, pins: DisplayPins) -> BootResult<Self> {
        Ok(Self {
            spi2,
            sclk: pins.sclk,
            miso: pins.miso,
            mosi: pins.mosi,
            cs: pins.cs,
            rst: pins.rst,
            hrdy: pins.hrdy,
            panel_en: PinDriver::output(pins.panel_en)?,
            ite_en: PinDriver::output(pins.ite_en)?,
            frames: Frames {
                front: FrameBuffer::new_boxed(),
                back: FrameBuffer::new_boxed(),
            },
            controller: None,
            controller_started: false,
        })
    }

    /// Draws `content`, plans the refresh, then updates the panel when the plan has steps.
    /// The controller stays powered between refreshes (no `SLEEP` until [`Self::power_off`]).
    /// Returns the new counters.
    ///
    /// # Errors
    /// Any pin, SPI or driver error. The caller logs it.
    pub fn refresh(
        &mut self,
        boot: Instant,
        input: &RefreshInput,
        content: &Content<'_, '_>,
    ) -> BootResult<RefreshCounters> {
        if input.counters.shown_hash == Some(input.hash) {
            log::info!("refresh plan: 0 steps");
            return Ok(input.counters);
        }
        let tap_begin = Instant::now();
        if self.show_feedback(boot, input, content)? {
            let ms = tap_begin.elapsed().as_millis();
            log::info!("{}", boot_log::tap_first_step(ms));
        }
        let draw_ms = draw(&mut self.frames, content);
        log_phase(boot, "frame drawn");
        let damage = match &content.damage {
            Some(regions) => damage_in_all(&self.frames.front, &self.frames.back, regions),
            None => self.frames.damage(),
        };
        let plan_of = if content.damage.is_some() {
            tap_plan
        } else {
            refresh_plan
        };
        let plan = plan_of(
            &damage,
            &input.counters,
            input.reason,
            input.now,
            input.hash,
        );
        log::info!("refresh plan: {} steps", plan.steps.len());
        let start = panel_start(&plan, self.controller_started);
        if start == PanelStart::Skip {
            return Ok(plan.counters);
        }
        let refresh_begin = Instant::now();
        log_panel_identity();
        let (counters, apply) = self.run_panel(boot, refresh_begin, start, &damage, &plan)?;
        if !content.feedback.is_empty() {
            let ms = tap_begin.elapsed().as_millis();
            log::info!("{}", boot_log::tap_final(ms));
        }
        log::info!(
            "{}",
            boot_log::tap_latency(
                draw_ms,
                apply.load_ms,
                apply.waveform_ms,
                tap_begin.elapsed().as_millis()
            )
        );
        log_phase(boot, "refresh done");
        Ok(counters)
    }

    /// The tap feedback (issue 335): the touched element inverted and the corner dot on the
    /// frame on the panel, shown with one DU update before the final frame is drawn. Nothing
    /// else changes. Returns true when the panel showed it.
    fn show_feedback(
        &mut self,
        boot: Instant,
        input: &RefreshInput,
        content: &Content<'_, '_>,
    ) -> BootResult<bool> {
        let Some(home) = content.home else {
            return Ok(false);
        };
        if content.feedback.is_empty() || !self.controller_started {
            return Ok(false);
        }
        self.frames.back.copy_from(&self.frames.front);
        home.draw_feedback(&mut self.frames.back, &content.feedback);
        let regions = feedback_areas(&content.feedback);
        let damage = damage_in_all(&self.frames.front, &self.frames.back, &regions);
        let plan = RefreshPlan {
            steps: feedback_steps(&damage),
            counters: input.counters,
        };
        let start = panel_start(&plan, self.controller_started);
        if start == PanelStart::Skip {
            return Ok(false);
        }
        let _ = self.run_panel(boot, Instant::now(), start, &damage, &plan)?;
        Ok(true)
    }

    /// Runs the deferred anti-ghost full GC16 of `plan` (issue 246) on the frame that is on
    /// the panel: the front frame goes to the back frame, and the plan loads and shows it.
    /// The idle loop calls this when the device is idle. Returns the new counters.
    ///
    /// # Errors
    /// Any pin, SPI or driver error. The caller logs it.
    pub fn refresh_idle_full(
        &mut self,
        boot: Instant,
        plan: &RefreshPlan,
    ) -> BootResult<RefreshCounters> {
        let start = panel_start(plan, self.controller_started);
        if start == PanelStart::Skip {
            return Ok(plan.counters);
        }
        let begin = Instant::now();
        self.frames.back.copy_from(&self.frames.front);
        let (counters, apply) = self.run_panel(boot, begin, start, &[], plan)?;
        log::info!(
            "{}",
            boot_log::idle_full(
                apply.load_ms,
                apply.waveform_ms,
                begin.elapsed().as_millis()
            )
        );
        Ok(counters)
    }

    /// Draws the grey bars, then times every waveform mode on the full frame and on a
    /// 400×300 rectangle (feature `mode-table`).
    ///
    /// # Errors
    /// Any pin, SPI or driver error. The caller logs it.
    pub fn mode_table(&mut self, boot: Instant) -> BootResult<()> {
        let _ = draw(&mut self.frames, &Content::bars());
        log_phase(boot, "frame drawn");
        log_panel_identity();
        self.run_mode_table(boot)
    }

    /// Sends `SLEEP` after `LUTAFSR` is idle, then cuts panel power before deep sleep.
    ///
    /// # Errors
    /// A pin, SPI or driver error.
    pub fn power_off(&mut self) -> BootResult<()> {
        if cfg!(any(feature = "test-pattern", feature = "mode-table")) {
            self.controller_started = false;
            self.controller = None;
            return Ok(());
        }
        if self.controller_started {
            self.sleep_controller()?;
        }
        self.controller_started = false;
        self.controller = None;
        self.ite_en.set_low()?;
        self.panel_en.set_low()?;
        log::info!("panel power off");
        Ok(())
    }

    /// Waits until `LUTAFSR` is 0, then sends `SLEEP` (issue 205 / 212).
    fn sleep_controller(&mut self) -> BootResult<()> {
        let (spi, cs, hrdy, _rst) = borrow_spi(
            &mut self.spi2,
            &mut self.sclk,
            &mut self.miso,
            &mut self.mosi,
            &mut self.cs,
            &mut self.hrdy,
            &mut self.rst,
        )?;
        let transport = Transport::new(
            bus(&spi, bsp::SPI_READ_HZ, bsp::SPI_DATA_HZ)?,
            cs,
            hrdy,
            yielding_delay(),
            bsp::HRDY_PHASE_TIMEOUT_MS,
        );
        let mut driver = It8951::new(transport);
        driver.sys_run()?;
        driver.sleep_for_power_off()?;
        Ok(())
    }

    fn run_panel(
        &mut self,
        boot: Instant,
        refresh_begin: Instant,
        start: PanelStart,
        damage: &[Area],
        plan: &RefreshPlan,
    ) -> BootResult<(RefreshCounters, refresh::ApplyTiming)> {
        if start == PanelStart::Cold {
            power_cycle(&mut self.ite_en, &mut self.panel_en, boot)?;
        }
        let wake_controller =
            match start {
                PanelStart::Wake => Some(self.controller.ok_or_else(|| {
                    std::io::Error::other("it8951 wake without img buffer address")
                })?),
                PanelStart::Cold | PanelStart::Skip => None,
            };
        let (spi, cs, hrdy, mut rst) = borrow_spi(
            &mut self.spi2,
            &mut self.sclk,
            &mut self.miso,
            &mut self.mosi,
            &mut self.cs,
            &mut self.hrdy,
            &mut self.rst,
        )?;
        let (mut driver, controller) = match start {
            PanelStart::Cold => cold_start_panel(boot, &spi, cs, hrdy, &mut rst)?,
            PanelStart::Wake => wake_start_panel(&spi, cs, hrdy, wake_controller.expect("wake"))?,
            PanelStart::Skip => unreachable!("caller checks skip"),
        };
        if start == PanelStart::Cold {
            self.controller = Some(controller);
            self.controller_started = true;
        }
        let timing = refresh::apply(
            &mut driver,
            controller.img_addr,
            &mut self.frames,
            damage,
            plan,
            refresh_begin,
        )?;
        up1sr_guard(&mut driver)?;
        log::info!(
            "{}",
            boot_log::bus_settle(timing.settle_load_us, driver.bus_settle_total_us())
        );
        drop(driver);
        Ok((plan.counters, timing))
    }

    fn run_mode_table(&mut self, boot: Instant) -> BootResult<()> {
        power_cycle(&mut self.ite_en, &mut self.panel_en, boot)?;
        let (spi, cs, hrdy, mut rst) = borrow_spi(
            &mut self.spi2,
            &mut self.sclk,
            &mut self.miso,
            &mut self.mosi,
            &mut self.cs,
            &mut self.hrdy,
            &mut self.rst,
        )?;
        let (mut driver, controller) = cold_start_panel(boot, &spi, cs, hrdy, &mut rst)?;
        self.controller = Some(controller);
        self.controller_started = true;
        mode_table_steps(&mut driver, controller.img_addr, self.frames.back.bytes())?;
        drop(driver);
        log_phase(boot, "mode-table done, panel asleep");
        Ok(())
    }
}

#[allow(unsafe_code)]
fn borrow_spi<'d>(
    spi2: &'d mut SPI2<'static>,
    sclk: &'d mut Gpio7<'static>,
    miso: &'d mut Gpio8<'static>,
    mosi: &'d mut Gpio9<'static>,
    cs: &'d mut Gpio10<'static>,
    hrdy: &'d mut Gpio13<'static>,
    rst: &'d mut Gpio12<'static>,
) -> BootResult<SpiSession<'d>> {
    let dma = DriverConfig::new().dma(Dma::Auto(bsp::SPI_DMA_BYTES));
    // SAFETY: `reborrow` lends peripherals the caller owns for this session. Every driver made
    // from these pins is dropped before the caller returns, and none is leaked.
    let (spi, mut cs, hrdy, mut rst) = unsafe {
        (
            SpiDriver::new(
                spi2.reborrow(),
                sclk.reborrow(),
                mosi.reborrow(),
                Some(miso.reborrow()),
                &dma,
            )?,
            PinDriver::output(cs.reborrow())?,
            PinDriver::input(hrdy.reborrow(), Pull::Floating)?,
            PinDriver::output(rst.reborrow())?,
        )
    };
    cs.set_high()?;
    rst.set_high()?;
    Ok((spi, cs, hrdy, rst))
}

fn log_panel_identity() {
    log::info!(
        "{}",
        boot_log::reset_reason(&format!("{:?}", ResetReason::get()))
    );
    log::info!("{}", boot_log::pins(&bsp::DISPLAY_PINS));
}

fn mode_table_steps(driver: &mut Driver<'_, '_>, img_addr: u32, src: &[u8]) -> BootResult<()> {
    for mode in mode_table::MODES {
        for area in mode_table::areas(mode_table::PANEL_W, mode_table::PANEL_H) {
            mode_table_one(driver, img_addr, src, mode, &area)?;
        }
    }
    driver.finish()?;
    Ok(())
}

fn mode_table_one(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    mode: &mode_table::ModeSpec,
    area: &mode_table::AreaSpec,
) -> BootResult<()> {
    use it8951_driver::display::Mode;

    let panel_area = it8951_driver::Area::new(area.x, area.y, area.w, area.h)?;
    let waveform = Mode::from(mode.value);
    let update_start = Instant::now();
    if waveform == Mode::INIT {
        driver.display_area(panel_area.mirror_x(), waveform)?;
    } else {
        driver.update_mirrored(img_addr, panel_area, src, waveform)?;
    }
    let update_ms = update_start.elapsed().as_millis();
    let wait_start = Instant::now();
    let timing = driver.wait_display_done(waveform)?;
    let limits = driver.timeouts();
    let lut_line = boot_log::lut_wait(
        timing.busy_from_ms,
        timing.busy_to_ms,
        limits.start_ms,
        limits.start_max_ms,
    );
    let display_ms = wait_start.elapsed().as_millis();
    log::info!(
        "{}",
        mode_table::run_line(
            mode.name,
            area.name,
            update_ms,
            bsp::SPI_DATA_HZ,
            &lut_line,
            display_ms,
        )
    );
    Ok(())
}

fn up1sr_guard(driver: &mut Driver<'_, '_>) -> BootResult<()> {
    if let Some(read) = driver.up1sr_guard()? {
        log::warn!("{}", boot_log::up1sr_fix(read, driver.up1sr_high()));
    }
    Ok(())
}

fn log_up1sr_start(start: &Up1srStart) {
    let line = boot_log::up1sr_start(start.first, start.second, start.value, start.fallback());
    if start.fallback() {
        log::warn!("{line}");
    } else {
        log::info!("{line}");
    }
}

fn cold_start_panel<'a, 'd>(
    boot: Instant,
    spi: &'a SpiDriver<'a>,
    cs: PinDriver<'d, Output>,
    hrdy: PinDriver<'d, Input>,
    rst: &mut PinDriver<'d, Output>,
) -> BootResult<(Driver<'a, 'd>, Controller)> {
    let transport = Transport::new(
        bus(spi, bsp::SPI_INIT_HZ, bsp::SPI_INIT_HZ)?,
        cs,
        hrdy,
        yielding_delay(),
        bsp::HRDY_PHASE_TIMEOUT_MS,
    );
    let mut driver = It8951::new(transport);
    driver.reset(rst, &mut Delay::new_default())?;
    let info = driver.init()?;
    log_phase(boot, "it8951 init");
    log::info!(
        "{}",
        boot_log::dev_info(
            info.width,
            info.height,
            info.img_buf_addr,
            &info.fw,
            &info.lut
        )
    );
    let (vcom_mv, vcom_written) = driver.vcom_ensure(BOARD_VCOM_MV)?;
    log::info!("{}", boot_log::vcom(vcom_mv, vcom_written));
    let up1sr = driver.up1sr_cold_read()?;
    log_up1sr_start(&up1sr);

    let (init_bus, cs, hrdy, delay) = driver.release().release();
    drop(init_bus);
    let transport = Transport::new(
        bus(spi, bsp::SPI_READ_HZ, bsp::SPI_DATA_HZ)?,
        cs,
        hrdy,
        delay,
        bsp::HRDY_PHASE_TIMEOUT_MS,
    );
    let mut driver = It8951::new(transport);
    driver.set_up1sr_high(up1sr.value);
    let controller = Controller {
        img_addr: info.img_buf_addr,
        up1sr_high: up1sr.value,
    };
    Ok((driver, controller))
}

fn wake_start_panel<'a, 'd>(
    spi: &'a SpiDriver<'a>,
    cs: PinDriver<'d, Output>,
    hrdy: PinDriver<'d, Input>,
    controller: Controller,
) -> BootResult<(Driver<'a, 'd>, Controller)> {
    let transport = Transport::new(
        bus(spi, bsp::SPI_READ_HZ, bsp::SPI_DATA_HZ)?,
        cs,
        hrdy,
        yielding_delay(),
        bsp::HRDY_PHASE_TIMEOUT_MS,
    );
    let mut driver = It8951::new(transport);
    driver.set_up1sr_high(controller.up1sr_high);
    driver.sys_run()?;
    Ok((driver, controller))
}

fn draw(frames: &mut Frames<Box<[u8]>>, content: &Content<'_, '_>) -> u128 {
    let start = Instant::now();
    match (content.home, content.offline) {
        (Some(home), None) => draw_home(frames, home, content),
        (None, Some(view)) => offline_screen::draw(&mut frames.back, view),
        (None, None) => e1003_core::pattern::grey_bars(&mut frames.back),
        (Some(_), Some(_)) => log::error!("display: home and offline both set"),
    }
    start.elapsed().as_millis()
}

fn draw_home(frames: &mut Frames<Box<[u8]>>, home: &Home<'_>, content: &Content<'_, '_>) {
    let start = Instant::now();
    if content.damage.is_some() {
        frames.back.copy_from(&frames.front);
    }
    let (mut chrome_end, mut list_end, mut lower_end) = (0u128, 0u128, 0u128);
    home.draw_marked(&mut frames.back, content.damage.as_deref(), &mut |part| {
        let now = start.elapsed().as_millis();
        match part {
            DrawPart::Chrome => chrome_end = now,
            DrawPart::List => list_end = now,
            DrawPart::Lower => lower_end = now,
        }
    });
    if let Some(press) = content.press {
        invert(&mut frames.back, press);
    }
    log::info!(
        "{}",
        boot_log::tap_draw_parts(
            chrome_end,
            list_end.saturating_sub(chrome_end),
            lower_end.saturating_sub(list_end)
        )
    );
}

impl Panel {
    /// Draws one ask screen with `draw` over the frame on the panel, then runs `step` (PRD
    /// voice-ask section 6). The shown hash is cleared, so the next calendar paint runs.
    ///
    /// # Errors
    /// A pin, SPI or driver error.
    pub fn ask_step(
        &mut self,
        boot: Instant,
        counters: &mut RefreshCounters,
        step: Step,
        draw: impl FnOnce(&mut FrameBuffer<Box<[u8]>>),
    ) -> BootResult<()> {
        self.frames.back.copy_from(&self.frames.front);
        draw(&mut self.frames.back);
        let partials = if step.area == Area::FULL {
            0
        } else {
            counters.partials.saturating_add(1)
        };
        let plan = RefreshPlan {
            steps: vec![step],
            counters: RefreshCounters {
                partials,
                shown_hash: None,
                ..*counters
            },
        };
        let start = panel_start(&plan, self.controller_started);
        let (next, _) = self.run_panel(boot, Instant::now(), start, &[step.area], &plan)?;
        *counters = next;
        Ok(())
    }
}

// Feature code at the end of the file: the default image keeps the same line numbers in its
// panic locations, so its sha256 stays the same (#293).
#[cfg(feature = "mic-test")]
fn screen_hash(screen: e1003_core::mic_test::Screen) -> u64 {
    use e1003_core::mic_test::Screen;
    match screen {
        Screen::Prompt => 1,
        Screen::Recording { left } => 2 + u64::from(left.unwrap_or(0)),
        Screen::Sleeping => 9,
        Screen::Result(capture) => 100 + u64::from(capture.recording),
    }
}

#[cfg(feature = "mic-test")]
impl Panel {
    /// Draws a mic-test screen on the whole panel and refreshes it.
    ///
    /// # Errors
    /// An allocation, pin, SPI or driver error.
    pub fn mic_screen(
        &mut self,
        boot: Instant,
        counters: &mut RefreshCounters,
        screen: e1003_core::mic_test::Screen,
    ) -> BootResult<()> {
        use e1003_core::mic_test::{self, Screen};

        mic_test::draw(&mut self.frames.back, screen);
        let damage = self.frames.damage();
        let reason = if matches!(screen, Screen::Prompt) {
            RefreshReason::Boot
        } else {
            RefreshReason::ViewChange
        };
        self.mic_refresh(boot, counters, &damage, reason, screen_hash(screen))
    }

    /// Redraws the countdown number only, with a DU partial refresh of its band (issue 308).
    ///
    /// # Errors
    /// An allocation, pin, SPI or driver error.
    pub fn mic_countdown(
        &mut self,
        boot: Instant,
        counters: &mut RefreshCounters,
        left: u8,
    ) -> BootResult<()> {
        use e1003_core::mic_test;

        self.frames.back.copy_from(&self.frames.front);
        mic_test::draw_countdown(&mut self.frames.back, left);
        let damage = [mic_test::COUNT_BAND_AREA];
        let hash = 10 + u64::from(left);
        self.mic_refresh(boot, counters, &damage, RefreshReason::Press, hash)
    }

    fn mic_refresh(
        &mut self,
        boot: Instant,
        counters: &mut RefreshCounters,
        damage: &[Area],
        reason: RefreshReason,
        hash: u64,
    ) -> BootResult<()> {
        let now = LocalTime {
            date: e1003_core::contract::Date {
                year: 2000,
                month: 1,
                day: 1,
            },
            hour: 0,
            minute: 0,
        };
        let plan = e1003_core::refresh_policy::refresh_plan(damage, counters, reason, now, hash);
        let start = panel_start(&plan, self.controller_started);
        if start != PanelStart::Skip {
            let (new_counters, _) = self.run_panel(boot, Instant::now(), start, damage, &plan)?;
            *counters = new_counters;
            self.frames.front.copy_from(&self.frames.back);
        }
        Ok(())
    }
}
