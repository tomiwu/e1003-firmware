//! ADC adapter of the battery sense (issue 84): GPIO40 enables the divider, GPIO1 is the
//! ADC1 input. The sequence is in `battery.rs`; the conversion to a percent is in core.

use esp_idf_svc::hal::adc::oneshot::config::{AdcChannelConfig, Calibration};
use esp_idf_svc::hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_svc::hal::adc::{ADC1, ADCCH0, ADCU1};
use esp_idf_svc::hal::delay::FreeRtos;
use esp_idf_svc::hal::gpio::{Gpio1, Gpio40, Output, PinDriver};
use esp_idf_svc::sys::{EspError, adc_atten_t_ADC_ATTEN_DB_12};

use e1003_core::status::{LOW_BATTERY_PERCENT, battery_mv_from_pin, battery_percent_from_pin};

use crate::battery::{self, Sense, SenseError};
use crate::boot_log;
use crate::bsp;

type Channel<'a> = AdcChannelDriver<'a, ADCCH0<ADCU1>, &'a AdcDriver<'a, ADCU1>>;

/// The divider enable and the ADC channel.
struct Sensor<'a> {
    enable: PinDriver<'a, Output>,
    adc: &'a AdcDriver<'a, ADCU1>,
    channel: Channel<'a>,
}

impl Sense for Sensor<'_> {
    fn set_divider(&mut self, on: bool) -> Result<(), SenseError> {
        let result = if on {
            self.enable.set_high()
        } else {
            self.enable.set_low()
        };
        result.map_err(|_| SenseError)
    }

    fn settle(&mut self) {
        FreeRtos::delay_ms(bsp::BATTERY_SETTLE_MS);
    }

    fn read_pin_mv(&mut self) -> Result<u16, SenseError> {
        // The first oneshot sample after channel setup can be stale.
        let _ = self.adc.read(&mut self.channel).map_err(|_| SenseError)?;
        self.adc.read(&mut self.channel).map_err(|_| SenseError)
    }
}

/// Battery charge in percent. `None` when the ADC setup or the read fails. The boot log has
/// the pin mV and the percent when the read succeeds.
pub fn battery_percent(adc1: ADC1<'_>, adc_pin: Gpio1<'_>, enable_pin: Gpio40<'_>) -> Option<u8> {
    match read(adc1, adc_pin, enable_pin) {
        Err(e) => {
            log::warn!(
                "battery: setup failed (gpio{} adc, gpio{} enable): {e}",
                bsp::BATTERY_ADC,
                bsp::BATTERY_EN
            );
            log::info!("battery: unknown");
            None
        }
        Ok(None) => {
            log::info!("battery: unknown");
            None
        }
        Ok(Some((pin_mv, percent))) => {
            let bat_mv = battery_mv_from_pin(pin_mv);
            match percent {
                Some(p) => {
                    log::info!("{}", boot_log::battery(pin_mv, bat_mv, p));
                    if p < LOW_BATTERY_PERCENT {
                        log::info!("{}", boot_log::battery_low(p));
                    }
                    Some(p)
                }
                None => {
                    log::info!("{}", boot_log::battery_unknown(pin_mv, bat_mv));
                    None
                }
            }
        }
    }
}

fn read(
    adc1: ADC1<'_>,
    adc_pin: Gpio1<'_>,
    enable_pin: Gpio40<'_>,
) -> Result<Option<(u16, Option<u8>)>, EspError> {
    let mut enable = PinDriver::output(enable_pin)?;
    enable.set_low()?;
    let adc = AdcDriver::new(adc1)?;
    let config = AdcChannelConfig {
        attenuation: adc_atten_t_ADC_ATTEN_DB_12,
        calibration: Calibration::Curve,
        ..Default::default()
    };
    let channel = AdcChannelDriver::new(&adc, adc_pin, &config)?;
    FreeRtos::delay_ms(bsp::BATTERY_ADC_READY_MS);
    let mut sensor = Sensor {
        enable,
        adc: &adc,
        channel,
    };
    let pin_mv = battery::sample_pin_mv(&mut sensor);
    Ok(pin_mv.map(|mv| (mv, battery_percent_from_pin(mv))))
}
