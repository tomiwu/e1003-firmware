//! PDM microphone on I2S0 PDM RX (#293): 16 kHz, 16-bit, mono PCM into a PSRAM buffer.
//! The `mic-test` build uses it now. The voice-ask recording (#287) uses this driver and the
//! pins in `bsp`; there is no second I2S PDM path.
use std::error::Error;

use esp_idf_svc::hal::delay::{FreeRtos, TickType};
use esp_idf_svc::hal::gpio::{Gpio38, Gpio41, Gpio42, Output, PinDriver};
use esp_idf_svc::hal::i2s::config::{
    Config, DataBitWidth, PdmRxClkConfig, PdmRxConfig, PdmRxGpioConfig, PdmRxSlotConfig, SlotMode,
};
use esp_idf_svc::hal::i2s::{I2S0, I2sDriver, I2sRx};

use crate::bsp;
use crate::mic_level::{self, EnableLevel};

/// Wait after the enable goes on, before the first sample, in milliseconds.
const SETTLE_MS: u32 = 50;
/// PCM samples that are read and dropped after the start (filter start-up, 100 ms).
const WARMUP_SAMPLES: usize = mic_level::WINDOW_SAMPLES;
/// Longest wait for one DMA read, in milliseconds.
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
            Config::default(),
            PdmRxClkConfig::from_sample_rate_hz(mic_level::SAMPLE_RATE_HZ),
            PdmRxSlotConfig::from_bits_per_sample_and_slot_mode(
                DataBitWidth::Bits16,
                SlotMode::Mono,
            ),
            PdmRxGpioConfig::new(false),
        );
        let i2s = I2sDriver::new_pdm_rx(i2s0, &config, pins.clock, pins.data)?;
        let enable = PinDriver::output(pins.enable)?;
        log::info!(
            "mic pins data={} clock={} enable={}",
            bsp::MIC_DATA,
            bsp::MIC_CLOCK,
            bsp::MIC_ENABLE
        );
        let mut mic = Self { i2s, enable, level };
        mic.power(false)?;
        Ok(mic)
    }

    /// The enable level of this microphone.
    pub fn level(&self) -> EnableLevel {
        self.level
    }

    /// Records `samples` PCM samples. The buffer is reserved first (PSRAM for a large buffer);
    /// a failed reserve is an error. `on_second` gets each whole second recorded before the
    /// end (1, 2, ...), while the channel runs (issue 308: the countdown).
    ///
    /// # Errors
    /// An allocation, I2S or GPIO error.
    pub fn record(
        &mut self,
        samples: usize,
        on_second: &mut dyn FnMut(usize),
    ) -> Result<Vec<i16>, Box<dyn Error>> {
        let mut pcm: Vec<i16> = Vec::new();
        pcm.try_reserve_exact(samples)?;
        self.power(true)?;
        FreeRtos::delay_ms(SETTLE_MS);
        let capture = self.capture(&mut pcm, samples, on_second);
        self.power(false)?;
        capture?;
        Ok(pcm)
    }

    /// Runs the I2S RX channel for one recording. The channel stops also after a read error.
    fn capture(
        &mut self,
        pcm: &mut Vec<i16>,
        samples: usize,
        on_second: &mut dyn FnMut(usize),
    ) -> Result<(), Box<dyn Error>> {
        self.i2s.rx_enable()?;
        let read = self.read(pcm, samples, on_second);
        let stop = self.i2s.rx_disable();
        read?;
        stop?;
        Ok(())
    }

    fn read(
        &mut self,
        pcm: &mut Vec<i16>,
        samples: usize,
        on_second: &mut dyn FnMut(usize),
    ) -> Result<(), Box<dyn Error>> {
        let mut bytes = [0u8; 1024];
        let timeout = TickType::new_millis(READ_TIMEOUT_MS).ticks();
        let mut dropped = 0;
        while dropped < WARMUP_SAMPLES * 2 {
            dropped += self.i2s.read(&mut bytes, timeout)?;
        }
        while pcm.len() < samples {
            let n = self.i2s.read(&mut bytes, timeout)?;
            let before = pcm.len();
            mic_level::push_le(pcm, bytes.get(..n).unwrap_or(&[]), samples);
            if let Some(second) = mic_level::second_mark(before, pcm.len(), samples) {
                on_second(second);
            }
        }
        Ok(())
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
