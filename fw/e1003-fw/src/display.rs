//! Display bring-up on the board: power, SPI2, IT8951 start, grey bars with GC16.
use std::error::Error;
use std::time::Instant;

use e1003_core::framebuffer::{FrameBuffer, Frames};
use esp_idf_svc::hal::delay::{Delay, FreeRtos};
use esp_idf_svc::hal::gpio::{
    Gpio7, Gpio8, Gpio9, Gpio10, Gpio11, Gpio12, Gpio13, Gpio21, Input, Output, PinDriver, Pull,
};
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SPI2, SpiBusDriver, SpiDriver};
use esp_idf_svc::hal::units::Hertz;
use it8951_driver::display::Mode;
use it8951_driver::driver::It8951;
use it8951_driver::image::{Endian, Rotation};
use it8951_driver::transport::Transport;
use it8951_driver::{Area, PANEL_HEIGHT, PANEL_WIDTH};

use crate::{boot_log, bsp};

type BootResult<T> = Result<T, Box<dyn Error>>;
type Bus<'a> = SpiBusDriver<'static, &'a mut SpiDriver<'static>>;
type Driver<'a> = It8951<Bus<'a>, PinDriver<'static, Output>, PinDriver<'static, Input>, Delay>;

fn log_phase(boot: Instant, name: &str) {
    log::info!("{}", boot_log::phase(name, boot.elapsed().as_millis()));
}

fn bus<'a>(spi: &'a mut SpiDriver<'static>, hz: u32) -> BootResult<Bus<'a>> {
    Ok(SpiBusDriver::new(spi, &Config::new().baudrate(Hertz(hz)))?)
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

/// Powers the panel, starts the IT8951 and shows the grey bars with GC16.
///
/// # Errors
/// Any pin, SPI or driver error. The caller logs it.
/// The two power enables, driven low after the refresh. Keep them until deep sleep: a dropped
/// `PinDriver` resets the pin, and the enable must not float on.
pub struct PowerOff {
    _panel_en: PinDriver<'static, Output>,
    _ite_en: PinDriver<'static, Output>,
}

pub fn bring_up(boot: Instant, spi2: SPI2<'static>, pins: DisplayPins) -> BootResult<PowerOff> {
    log::info!("{}", boot_log::pins(&bsp::DISPLAY_PINS));
    let mut panel_en = PinDriver::output(pins.panel_en)?;
    let mut ite_en = PinDriver::output(pins.ite_en)?;
    panel_en.set_high()?;
    ite_en.set_high()?;
    FreeRtos::delay_ms(bsp::POWER_ON_MS);
    log_phase(boot, "power on");

    let dma = DriverConfig::new().dma(Dma::Auto(bsp::SPI_DMA_BYTES));
    let mut spi = SpiDriver::new(spi2, pins.sclk, pins.mosi, Some(pins.miso), &dma)?;
    let mut cs = PinDriver::output(pins.cs)?;
    cs.set_high()?;
    let hrdy = PinDriver::input(pins.hrdy, Pull::Floating)?;
    let mut rst = PinDriver::output(pins.rst)?;

    let transport = Transport::new(
        bus(&mut spi, bsp::SPI_INIT_HZ)?,
        cs,
        hrdy,
        Delay::new_default(),
        bsp::HRDY_PHASE_TIMEOUT_MS,
    );
    let mut driver: Driver<'_> = It8951::new(transport);
    driver.reset(&mut rst, &mut Delay::new_default())?;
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
    log::info!("{}", boot_log::vcom(driver.vcom_read()?));

    let (init_bus, cs, hrdy, delay) = driver.release().release();
    drop(init_bus);
    let transport = Transport::new(
        bus(&mut spi, bsp::SPI_IMAGE_HZ)?,
        cs,
        hrdy,
        delay,
        bsp::HRDY_PHASE_TIMEOUT_MS,
    );
    let mut driver: Driver<'_> = It8951::new(transport);

    let mut frames = Frames {
        front: FrameBuffer::new_boxed(),
        back: FrameBuffer::new_boxed(),
    };
    e1003_core::pattern::grey_bars(&mut frames.back);
    log_phase(boot, "frame drawn");

    let full = Area::new(0, 0, PANEL_WIDTH, PANEL_HEIGHT)?;
    let src = frames.back.bytes();
    driver.load_area(info.img_buf_addr, full, src, Endian::Big, Rotation::Rot0)?;
    log_phase(boot, "image loaded");
    driver.display_area(full, Mode::GC16)?;
    driver.finish()?;
    let damage = frames.damage();
    frames.commit(&damage);
    log_phase(boot, "gc16 done, panel asleep");
    drop(driver);
    ite_en.set_low()?;
    panel_en.set_low()?;
    log_phase(boot, "panel power off");
    Ok(PowerOff {
        _panel_en: panel_en,
        _ite_en: ite_en,
    })
}
