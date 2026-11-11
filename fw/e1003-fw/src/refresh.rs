//! Applies a core refresh plan with the IT8951 driver (issue 024, ADR 0004).
//! No policy here: the plan from `refresh_policy::refresh_plan` decides the areas and modes.

use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan};
use std::time::Instant;

use it8951_driver::display::Mode;

use crate::boot_log;
use crate::bsp;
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

/// Runs the steps of `plan`: INIT clears the area without an image; the other modes load the
/// back frame area and show it. The panel is mirrored on X, so the load and the display use
/// the mirrored area. No frame goes out between the load end and the display command (the
/// order of the reference driver). After each display command the driver waits for the
/// waveform, then the step logs the times and checks the frame memory. The driver sleeps after
/// the last step. After the steps, the damage areas go into the front frame.
///
/// # Errors
/// The first driver error. The front frame is not changed then. A late LUT start is a WARN log
/// line, not an error.
pub fn apply(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    frames: &mut Frames<Box<[u8]>>,
    damage: &[Area],
    plan: &RefreshPlan,
    refresh_begin: Instant,
) -> BootResult<()> {
    if plan.steps.is_empty() {
        return Ok(());
    }
    let mut logged_start = false;
    for step in &plan.steps {
        if !logged_start {
            log::info!(
                "{}",
                boot_log::refresh_to_display(refresh_begin.elapsed().as_millis())
            );
            logged_start = true;
        }
        let a = it8951_driver::Area::new(step.area.x, step.area.y, step.area.w, step.area.h)?;
        show(driver, img_addr, a, step.mode, frames.back.bytes())?;
    }
    driver.finish()?;
    frames.commit(damage);
    Ok(())
}

/// Sends one step, waits for the waveform, then checks the frame memory of a loaded area.
fn show(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    area: it8951_driver::Area,
    m: RefreshMode,
    src: &[u8],
) -> BootResult<()> {
    let start = Instant::now();
    if m == RefreshMode::Init {
        driver.display_area(area.mirror_x(), mode(m))?;
    } else {
        driver.update_mirrored(img_addr, area, src, mode(m))?;
    }
    log::info!(
        "{}",
        boot_log::update_done(start.elapsed().as_millis(), bsp::SPI_DATA_HZ)
    );
    wait(driver)?;
    if m != RefreshMode::Init {
        verify(driver, img_addr, area, src)?;
    }
    Ok(())
}

/// Waits for the waveform and logs its busy time.
fn wait(driver: &mut Driver<'_, '_>) -> BootResult<()> {
    let start = Instant::now();
    let timing = driver.wait_display_done()?;
    let limits = driver.timeouts();
    let line = boot_log::lut_wait(
        timing.busy_from_ms,
        timing.busy_to_ms,
        limits.start_ms,
        limits.start_max_ms,
    );
    if timing.started_late(limits.start_ms) {
        log::warn!("{line}");
    } else {
        log::info!("{line}");
    }
    log::info!(
        "{}",
        boot_log::step_done("display", start.elapsed().as_millis())
    );
    Ok(())
}

/// Reads back the load address and four words of frame memory, after the waveform.
fn verify(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    area: it8951_driver::Area,
    src: &[u8],
) -> BootResult<()> {
    let lisar = driver.read_load_address()?;
    log::info!("{}", boot_log::lisar(lisar, img_addr));
    let probes = driver.probe_mirrored_load(img_addr, area, src)?;
    let words: Vec<(u16, u16, u16)> = probes
        .iter()
        .map(|p| (p.pixel, p.expected, p.got))
        .collect();
    log::info!("{}", boot_log::readback(&words));
    Ok(())
}
