//! Display bring-up on the board: power, SPI2, IT8951 start, grey bars with GC16.
use std::error::Error;
use std::time::Instant;

use e1003_core::framebuffer::{FrameBuffer, Frames};
use esp_idf_svc::hal::delay::{Delay, FreeRtos};
use esp_idf_svc::hal::gpio::{Input, Output, PinDriver, Pull};
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
use esp_idf_svc::hal::spi::{Dma, SpiBusDriver, SpiDriver};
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

/// Powers the panel, starts the IT8951 and shows the grey bars with GC16.
///
/// # Errors
/// Any pin, SPI or driver error. The caller logs it.
pub fn bring_up(boot: Instant) -> BootResult<()> {
    log::info!("{}", boot_log::pins(&bsp::DISPLAY_PINS));
    let p = Peripherals::take()?;
    let mut panel_en = PinDriver::output(p.pins.gpio11)?;
    let mut ite_en = PinDriver::output(p.pins.gpio21)?;
    panel_en.set_high()?;
    ite_en.set_high()?;
    FreeRtos::delay_ms(bsp::POWER_ON_MS);
    log_phase(boot, "power on");

    let dma = DriverConfig::new().dma(Dma::Auto(bsp::SPI_DMA_BYTES));
    let mut spi = SpiDriver::new(p.spi2, p.pins.gpio7, p.pins.gpio9, Some(p.pins.gpio8), &dma)?;
    let mut cs = PinDriver::output(p.pins.gpio10)?;
    cs.set_high()?;
    let hrdy = PinDriver::input(p.pins.gpio13, Pull::Floating)?;
    let mut rst = PinDriver::output(p.pins.gpio12)?;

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
    Ok(())
}
