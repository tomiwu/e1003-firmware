//! Applies a core refresh plan with the IT8951 driver (issue 212, ADR 0004).

use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan};
use std::time::Instant;

use it8951_driver::display::Mode;
use it8951_driver::window::WindowRect;

use crate::boot_log;
use crate::bsp;
use crate::display::{BootResult, Driver};
use crate::partial_settings;

/// The driver mode of a plan mode (`ESPHome`: content uses index 2, never index 3).
#[must_use]
pub fn mode(m: RefreshMode) -> Mode {
    match m {
        RefreshMode::Init => Mode::INIT,
        RefreshMode::Du => Mode::DU,
        RefreshMode::Gc16 | RefreshMode::Gl16 => Mode::GC16,
    }
}

/// Runs the steps of `plan` with the `ESPHome` area path (variant A or B).
///
/// The driver does not wait after `DPY_AREA`, does not read back frame memory and does not
/// send `SLEEP` between steps. The next load waits on `LUTAFSR` first.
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
    log::info!(
        "{}",
        boot_log::refresh_to_display(refresh_begin.elapsed().as_millis())
    );
    let path = if partial_settings::is_two_pass() {
        'B'
    } else {
        'A'
    };
    let mut step_no = 0usize;
    for step in &plan.steps {
        step_no = run_step(driver, img_addr, frames.back.bytes(), step, step_no, path)?;
    }
    frames.commit(damage);
    Ok(())
}

fn run_step(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    step: &e1003_core::refresh_policy::Step,
    step_no: usize,
    path: char,
) -> BootResult<usize> {
    if step.mode == RefreshMode::Init {
        let n = step_no + 1;
        show_init(driver, step.area, n, path)?;
        return Ok(n);
    }
    let two_pass = partial_settings::is_two_pass() && step.mode != RefreshMode::Du;
    if two_pass {
        let clear_no = step_no + 1;
        show_clear(driver, img_addr, step.area, clear_no, path)?;
        let content_no = clear_no + 1;
        show_content(
            driver,
            img_addr,
            step.area,
            src,
            content_no,
            path,
            2,
            partial_settings::two_pass_grey().mode(),
        )?;
        return Ok(content_no);
    }
    let n = step_no + 1;
    show_content(
        driver,
        img_addr,
        step.area,
        src,
        n,
        path,
        1,
        mode(step.mode),
    )?;
    Ok(n)
}

fn show_init(
    driver: &mut Driver<'_, '_>,
    area: Area,
    step_no: usize,
    path: char,
) -> BootResult<()> {
    let start = Instant::now();
    let panel = it8951_driver::Area::new(area.x, area.y, area.w, area.h)?;
    driver.display_area(panel.mirror_x(), Mode::INIT)?;
    let load_ms = start.elapsed().as_millis();
    log::info!(
        "{}",
        boot_log::refresh_step_partial(step_no, path, 1, 0, panel.w, panel.h, load_ms, 0)
    );
    Ok(())
}

fn show_clear(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    area: Area,
    step_no: usize,
    path: char,
) -> BootResult<()> {
    let start = Instant::now();
    driver.clear_window_esphome(img_addr, window_rect(area))?;
    let load_ms = start.elapsed().as_millis();
    log::info!("{}", boot_log::update_done(load_ms, bsp::SPI_DATA_HZ));
    log::info!(
        "{}",
        boot_log::refresh_step_partial(step_no, path, 1, 1, area.w, area.h, load_ms, 0)
    );
    Ok(())
}

fn show_content(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    area: Area,
    src: &[u8],
    step_no: usize,
    path: char,
    pass: u8,
    driver_mode: Mode,
) -> BootResult<()> {
    let start = Instant::now();
    driver.update_window_esphome(img_addr, window_rect(area), src, driver_mode)?;
    let load_ms = start.elapsed().as_millis();
    log::info!("{}", boot_log::update_done(load_ms, bsp::SPI_DATA_HZ));
    log::info!(
        "{}",
        boot_log::refresh_step_partial(
            step_no,
            path,
            pass,
            driver_mode.0,
            area.w,
            area.h,
            load_ms,
            0
        )
    );
    Ok(())
}

fn window_rect(area: Area) -> WindowRect {
    WindowRect {
        x: area.x,
        y: area.y,
        w: area.w,
        h: area.h,
    }
}
