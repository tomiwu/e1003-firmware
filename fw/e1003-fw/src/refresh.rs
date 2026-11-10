//! Applies a core refresh plan with the IT8951 driver (issue 024, ADR 0004).
//! No policy here: the plan from `refresh_policy::refresh_plan` decides the areas and modes.

use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan};
use std::time::Instant;

use it8951_driver::display::Mode;
use it8951_driver::driver::Error as DriverError;

use crate::boot_log;
use crate::display::{BootResult, Driver};

/// The driver mode of a plan mode.
#[must_use]
pub fn mode(m: RefreshMode) -> Mode {
    match m {
        RefreshMode::Init => Mode::INIT,
        RefreshMode::Du => Mode::DU,
        RefreshMode::Gl16 => Mode::GL16,
        RefreshMode::Gc16 => Mode::GC16,
    }
}

/// Runs the steps of `plan`: INIT clears the area without an image; the other modes first load
/// the back frame area. The panel is mirrored on X, so the load and the display use the
/// mirrored area. After each display command the driver waits for the waveform to start and
/// to end, then the step logs the times. The driver sleeps after the last step.
/// After the steps, the damage areas go into the front frame.
///
/// # Errors
/// The first driver error. The front frame is not changed then. A LUT engine that never gets
/// busy is an error (`NoWaveform`).
pub fn apply(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    frames: &mut Frames<Box<[u8]>>,
    damage: &[Area],
    plan: &RefreshPlan,
) -> BootResult<()> {
    if plan.steps.is_empty() {
        return Ok(());
    }
    for step in &plan.steps {
        let a = it8951_driver::Area::new(step.area.x, step.area.y, step.area.w, step.area.h)?;
        if step.mode != RefreshMode::Init {
            load(driver, img_addr, a, frames.back.bytes())?;
        }
        show(driver, a, step.mode)?;
    }
    driver.finish()?;
    frames.commit(damage);
    Ok(())
}

/// Loads the area, then checks the load address and four words of frame memory.
fn load(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    area: it8951_driver::Area,
    src: &[u8],
) -> BootResult<()> {
    let start = Instant::now();
    driver.load_area_mirrored(img_addr, area, src)?;
    log::info!(
        "{}",
        boot_log::step_done("load", start.elapsed().as_millis())
    );
    let lisar = driver.read_load_address()?;
    log::info!("{}", boot_log::lisar(lisar, img_addr));
    let probes = driver.probe_mirrored_load(img_addr, area, src)?;
    let words: Vec<(usize, u16, u16)> =
        probes.iter().map(|p| (p.word, p.expected, p.got)).collect();
    log::info!("{}", boot_log::readback(&words));
    Ok(())
}

/// Shows the mirrored area and waits for the waveform.
fn show(driver: &mut Driver<'_, '_>, area: it8951_driver::Area, m: RefreshMode) -> BootResult<()> {
    let start = Instant::now();
    driver.display_area(area.mirror_x(), mode(m))?;
    let waited = driver.wait_display_done();
    if let Err(DriverError::NoWaveform { waited_ms }) = &waited {
        log::error!("{}", boot_log::lut_never_busy(*waited_ms));
    }
    let timing = waited?;
    log::info!(
        "{}",
        boot_log::lut_busy(timing.busy_from_ms, timing.busy_to_ms)
    );
    log::info!(
        "{}",
        boot_log::step_done("display", start.elapsed().as_millis())
    );
    Ok(())
}
