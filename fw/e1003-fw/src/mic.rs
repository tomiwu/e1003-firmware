use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Instant;

use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::gpio::{Gpio38, Gpio41, Gpio42, Output, PinDriver};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, PdmRxClkConfig, PdmRxConfig, PdmRxGpioConfig, PdmRxSlotConfig, SlotMode,
};
use esp_idf_svc::hal::i2s::{I2S0, I2sDriver, I2sRx};

use crate::ask_audio::{self, Flow};
use crate::mic_level::{self, EnableLevel};
use crate::{bsp, elapsed_ms};

/// Stack bytes of the microphone thread ([`ask_audio::spawn_capture`]).
pub const STACK: usize = 8 * 1024;
const SETTLE_MS: u32 = 50;
const WARMUP_SAMPLES: usize = ask_audio::SAMPLE_RATE_HZ as usize / 10;
const _: () = assert!(ask_audio::SAMPLE_RATE_HZ == mic_level::SAMPLE_RATE_HZ);
const READ_TIMEOUT_MS: u64 = 1000;

/// The microphone pins.
pub struct MicPins {
    /// PDM data (`bsp::MIC_DATA`).
    pub data: Gpio41<'static>,
    /// PDM clock (`bsp::MIC_CLOCK`).
    pub clock: Gpio42<'static>,
    /// Enable (`bsp::MIC_ENABLE`).
    pub enable: Gpio38<'static>,
}

/// The PDM microphone. The enable stays off between recordings.
pub struct Mic {
    i2s: I2sDriver<'static, I2sRx>,
    enable: PinDriver<'static, Output>,
    level: EnableLevel,
}

impl Mic {
    /// Opens I2S0 in PDM RX mode and sets the enable off.
    ///
    /// # Errors
    /// An I2S or GPIO error.
    pub fn new(
        i2s0: I2S0<'static>,
        pins: MicPins,
        level: EnableLevel,
    ) -> Result<Self, Box<dyn Error>> {
        let config = PdmRxConfig::new(
            Config::default()
                .dma_buffer_count(bsp::MIC_DMA_BUFFERS)
                .frames_per_buffer(bsp::MIC_DMA_FRAMES),
            PdmRxClkConfig::from_sample_rate_hz(ask_audio::SAMPLE_RATE_HZ),
            PdmRxSlotConfig::from_bits_per_sample_and_slot_mode(
                DataBitWidth::Bits16,
                SlotMode::Mono,
            ),
            PdmRxGpioConfig::new(false),
        );
        let i2s = I2sDriver::new_pdm_rx(i2s0, &config, pins.clock, pins.data)?;
        let enable = PinDriver::output(pins.enable)?;
        log::info!(
            "mic pins data={} clock={} enable={} dma_bytes={}",
            bsp::MIC_DATA,
            bsp::MIC_CLOCK,
            bsp::MIC_ENABLE,
            bsp::MIC_DMA_BYTES
        );
        let mut mic = Self { i2s, enable, level };
        mic.power(false)?;
        Ok(mic)
    }

    /// The enable level of this microphone.
    pub fn level(&self) -> EnableLevel {
        self.level
    }

    /// Records and sends each read (16-bit little-endian PCM) with its ms since `boot` to
    /// `tx`, until `stop` is set or the receiver is gone. The ask flow and the mic test run this
    /// in its own thread ([`ask_audio::spawn_capture`]) before the first panel refresh, so the
    /// refresh does not delay the first sample and loses no sample.
    ///
    /// # Errors
    /// An I2S or GPIO error.
    pub fn stream(
        &mut self,
        boot: Instant,
        stop: &AtomicBool,
        tx: &Sender<(u64, Vec<u8>)>,
    ) -> Result<(), Box<dyn Error>> {
        self.run(boot, &mut |chunk| {
            let sent = tx.send((elapsed_ms(boot), chunk.to_vec()));
            if stop.load(Ordering::Relaxed) || sent.is_err() {
                Flow::Stop
            } else {
                Flow::More
            }
        })
    }

    fn run(
        &mut self,
        boot: Instant,
        sink: &mut dyn FnMut(&[u8]) -> Flow,
    ) -> Result<(), Box<dyn Error>> {
        self.power(true)?;
        FreeRtos::delay_ms(SETTLE_MS);
        let capture = self.capture(boot, sink);
        self.power(false)?;
        capture
    }

    /// Runs the I2S RX channel for one recording. The channel stops also after a read error.
    fn capture(
        &mut self,
        boot: Instant,
        sink: &mut dyn FnMut(&[u8]) -> Flow,
    ) -> Result<(), Box<dyn Error>> {
        self.i2s.rx_enable()?;
        let read = self.read(boot, sink);
        let stop = self.i2s.rx_disable();
        read?;
        stop?;
        Ok(())
    }

    fn read(
        &mut self,
        boot: Instant,
        sink: &mut dyn FnMut(&[u8]) -> Flow,
    ) -> Result<(), Box<dyn Error>> {
        let mut bytes = [0u8; bsp::MIC_DMA_BUFFER_BYTES];
        let timeout = TickType::new_millis(READ_TIMEOUT_MS).ticks();
        let mut dropped = 0;
        while dropped < WARMUP_SAMPLES * 2 {
            dropped += self.i2s.read(&mut bytes, timeout)?;
        }
        let mut first = true;
        loop {
            let n = self.i2s.read(&mut bytes, timeout)?;
            let chunk = bytes.get(..n).unwrap_or(&[]);
            if first && chunk.len() >= 2 {
                first = false;
                let line = ask_audio::mark_line(ask_audio::Mark::FirstSample, elapsed_ms(boot));
                log::info!("{line}");
            }
            if sink(chunk) == Flow::Stop {
                return Ok(());
            }
        }
    }

    fn power(&mut self, on: bool) -> Result<(), Box<dyn Error>> {
        if on == (self.level == EnableLevel::High) {
            self.enable.set_high()?;
        } else {
            self.enable.set_low()?;
        }
        Ok(())
    }
}
