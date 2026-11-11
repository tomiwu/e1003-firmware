//! Display bring-up on the board: power, SPI2, IT8951 start, grey bars with GC16.
use std::error::Error;
use std::time::Instant;

use e1003_core::framebuffer::{Area, FrameBuffer, Frames};
use e1003_core::home::{Home, invert};
use e1003_core::layout::Rect;
use e1003_core::offline_screen::{self, OfflineView};
use e1003_core::panel_session::{PanelStart, panel_start};
use e1003_core::refresh_policy::{LocalTime, RefreshCounters, RefreshReason, refresh_plan};
use esp_idf_svc::hal::delay::{Delay, FreeRtos};
use esp_idf_svc::hal::gpio::{
    Gpio7, Gpio8, Gpio9, Gpio10, Gpio11, Gpio12, Gpio13, Gpio21, Input, Output, PinDriver, Pull,
};
use esp_idf_svc::hal::reset::ResetReason;
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SPI2, SpiBusDriver, SpiDriver};
use esp_idf_svc::hal::units::Hertz;
use it8951_driver::driver::It8951;
use it8951_driver::transport::Transport;
use it8951_driver::vcom::BOARD_VCOM_MV;

use crate::{boot_log, bsp, refresh};

pub type BootResult<T> = Result<T, Box<dyn Error>>;
pub type Bus<'a, 'd> = SpiBusDriver<'d, &'a mut SpiDriver<'d>>;
pub type Driver<'a, 'd> = It8951<Bus<'a, 'd>, PinDriver<'d, Output>, PinDriver<'d, Input>, Delay>;

/// Waits of this length or longer yield to FreeRTOS. Shorter waits spin.
const YIELD_THRESHOLD_US: u32 = 1000;

/// Delay for the BUSY wait. It yields to FreeRTOS so that IDLE0 can feed the task watchdog.
fn yielding_delay() -> Delay {
    Delay::new(YIELD_THRESHOLD_US)
}

fn log_phase(boot: Instant, name: &str) {
    log::info!("{}", boot_log::phase(name, boot.elapsed().as_millis()));
}

fn bus<'a, 'd>(spi: &'a mut SpiDriver<'d>, hz: u32) -> BootResult<Bus<'a, 'd>> {
    Ok(SpiBusDriver::new(spi, &Config::new().baudrate(Hertz(hz)))?)
}

/// Both enables low for `POWER_OFF_MS`, then high for `POWER_ON_MS`. CS and RST are high
/// before the enables go high.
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
        }
    }

    /// Limits the refresh to `damage`, and draws `press` inverted.
    #[must_use]
    pub fn partial(mut self, press: Option<Rect>, damage: Vec<Area>) -> Self {
        self.press = press;
        self.damage = Some(damage);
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
    img_buf_addr: Option<u32>,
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
            img_buf_addr: None,
            controller_started: false,
        })
    }

    /// Draws `content`, plans the refresh, then updates the panel when the plan has steps.
    /// The controller stays powered and sleeps between refreshes. Returns the new counters.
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
        draw(&mut self.frames.back, content);
        log_phase(boot, "frame drawn");
        let damage = content
            .damage
            .clone()
            .unwrap_or_else(|| self.frames.damage());
        let plan = refresh_plan(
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
        log::info!(
            "{}",
            boot_log::reset_reason(&format!("{:?}", ResetReason::get()))
        );
        log::info!("{}", boot_log::pins(&bsp::DISPLAY_PINS));
        let result = self.run_panel(boot, refresh_begin, start, input, content, &damage, &plan);
        log_phase(boot, "refresh done, panel asleep");
        result
    }

    /// Cuts panel power before deep sleep.
    ///
    /// # Errors
    /// A pin error.
    pub fn power_off(&mut self) -> BootResult<()> {
        self.controller_started = false;
        self.img_buf_addr = None;
        if cfg!(feature = "test-pattern") {
            return Ok(());
        }
        self.ite_en.set_low()?;
        self.panel_en.set_low()?;
        log::info!("panel power off");
        Ok(())
    }

    #[allow(unsafe_code)] // `reborrow` is unsafe in esp-idf-hal; see the SAFETY comment.
    fn run_panel(
        &mut self,
        boot: Instant,
        refresh_begin: Instant,
        start: PanelStart,
        _input: &RefreshInput,
        content: &Content<'_, '_>,
        damage: &[Area],
        plan: &e1003_core::refresh_policy::RefreshPlan,
    ) -> BootResult<RefreshCounters> {
        let dma = DriverConfig::new().dma(Dma::Auto(bsp::SPI_DMA_BYTES));
        // SAFETY: `reborrow` lends a peripheral that `self` owns. Every driver made here is
        // dropped before `run_panel` returns, none is leaked, and `&mut self` blocks other use of
        // the peripherals while they are lent.
        let (mut spi, mut cs, hrdy, mut rst) = unsafe {
            (
                SpiDriver::new(
                    self.spi2.reborrow(),
                    self.sclk.reborrow(),
                    self.mosi.reborrow(),
                    Some(self.miso.reborrow()),
                    &dma,
                )?,
                PinDriver::output(self.cs.reborrow())?,
                PinDriver::input(self.hrdy.reborrow(), Pull::Floating)?,
                PinDriver::output(self.rst.reborrow())?,
            )
        };
        cs.set_high()?;
        rst.set_high()?;

        let (driver, img_addr) = match start {
            PanelStart::Cold => self.cold_start(boot, &mut spi, cs, hrdy, &mut rst)?,
            PanelStart::Wake => self.wake_start(&mut spi, cs, hrdy)?,
            PanelStart::Skip => unreachable!("caller checks skip"),
        };
        let mut driver = driver;
        refresh::apply(
            &mut driver,
            img_addr,
            &mut self.frames,
            damage,
            plan,
            refresh_begin,
        )?;
        drop(driver);
        Ok(plan.counters)
    }

    fn cold_start<'a, 'd>(
        &mut self,
        boot: Instant,
        spi: &'a mut SpiDriver<'d>,
        cs: PinDriver<'d, Output>,
        hrdy: PinDriver<'d, Input>,
        rst: &mut PinDriver<'d, Output>,
    ) -> BootResult<(Driver<'a, 'd>, u32)> {
        power_cycle(&mut self.ite_en, &mut self.panel_en, boot)?;
        let transport = Transport::new(
            bus(spi, bsp::SPI_INIT_HZ)?,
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
        self.img_buf_addr = Some(info.img_buf_addr);
        self.controller_started = true;

        let (init_bus, cs, hrdy, delay) = driver.release().release();
        drop(init_bus);
        let transport = Transport::new(
            bus(spi, bsp::SPI_DATA_HZ)?,
            cs,
            hrdy,
            delay,
            bsp::HRDY_PHASE_TIMEOUT_MS,
        );
        Ok((It8951::new(transport), info.img_buf_addr))
    }

    fn wake_start<'a, 'd>(
        &mut self,
        spi: &'a mut SpiDriver<'d>,
        cs: PinDriver<'d, Output>,
        hrdy: PinDriver<'d, Input>,
    ) -> BootResult<(Driver<'a, 'd>, u32)> {
        let img_addr = self
            .img_buf_addr
            .ok_or_else(|| std::io::Error::other("it8951 wake without img buffer address"))?;
        let transport = Transport::new(
            bus(spi, bsp::SPI_DATA_HZ)?,
            cs,
            hrdy,
            yielding_delay(),
            bsp::HRDY_PHASE_TIMEOUT_MS,
        );
        let mut driver = It8951::new(transport);
        driver.sys_run()?;
        Ok((driver, img_addr))
    }
}

/// Draws the content into the back frame.
fn draw(back: &mut FrameBuffer<Box<[u8]>>, content: &Content<'_, '_>) {
    match (content.home, content.offline) {
        (Some(home), None) => {
            home.draw_base(back);
            home.draw_main(back);
            if let Some(press) = content.press {
                invert(back, press);
            }
        }
        (None, Some(view)) => offline_screen::draw(back, view),
        (None, None) => e1003_core::pattern::grey_bars(back),
        (Some(_), Some(_)) => log::error!("display: home and offline both set"),
    }
}
