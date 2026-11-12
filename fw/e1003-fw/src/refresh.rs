//! Applies a core refresh plan with the IT8951 driver (issue 212 / 214, ADR 0004).

use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan};
use std::time::Instant;

use it8951_driver::display::Mode;
use it8951_driver::window::WindowRect;

use crate::boot_log::{self, PartialStep};
use crate::bsp;
use crate::display::{BootResult, Driver};
use crate::partial_settings;

/// Timing of one apply: pixel loads and the final waveform wait (issue 214).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApplyTiming {
    /// Time spent loading areas into controller memory, in milliseconds.
    pub load_ms: u128,
    /// Time spent waiting for the last waveform, in milliseconds.
    pub waveform_ms: u128,
}

/// The driver mode of a plan mode (`ESPHome`: content uses index 2, never index 3).
#[must_use]
pub fn mode(m: RefreshMode) -> Mode {
    match m {
        RefreshMode::Init => Mode::INIT,
        RefreshMode::Du => Mode::DU,
        RefreshMode::Gc16 | RefreshMode::Gl16 => Mode::GC16,
    }
}

/// Runs the steps of `plan`: load all areas, then display all, then wait once (issue 214).
///
/// The driver does not send `SLEEP` here. `SLEEP` waits on `LUTAFSR` in `power_off`.
pub fn apply(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    frames: &mut Frames<Box<[u8]>>,
    damage: &[Area],
    plan: &RefreshPlan,
    refresh_begin: Instant,
) -> BootResult<ApplyTiming> {
    if plan.steps.is_empty() {
        return Ok(ApplyTiming::default());
    }
    log::info!(
        "{}",
        boot_log::refresh_to_display(refresh_begin.elapsed().as_millis())
    );
    let path = partial_settings::path_letter();
    let timing = if has_init(plan) {
        apply_with_init(driver, img_addr, frames.back.bytes(), plan, path)?
    } else if partial_settings::is_two_pass() {
        apply_two_pass(driver, img_addr, frames.back.bytes(), plan, path)?
    } else {
        apply_parallel(driver, img_addr, frames.back.bytes(), plan, path)?
    };
    frames.commit(damage);
    Ok(timing)
}

fn has_init(plan: &RefreshPlan) -> bool {
    plan.steps.iter().any(|s| s.mode == RefreshMode::Init)
}

fn apply_with_init(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    plan: &RefreshPlan,
    path: char,
) -> BootResult<ApplyTiming> {
    let mut step_no = 0usize;
    let mut load_ms = 0u128;
    let mut waveform_ms = 0u128;
    for step in &plan.steps {
        if step.mode == RefreshMode::Init {
            step_no += 1;
            show_init(driver, step.area, step_no, path)?;
            continue;
        }
        let areas = [(window_rect(step.area), mode(step.mode))];
        let (load, wave) = run_parallel(driver, img_addr, src, &areas, step_no, path)?;
        step_no += 1;
        load_ms = load_ms.saturating_add(load);
        waveform_ms = waveform_ms.saturating_add(wave);
    }
    Ok(ApplyTiming {
        load_ms,
        waveform_ms,
    })
}

fn apply_two_pass(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    plan: &RefreshPlan,
    path: char,
) -> BootResult<ApplyTiming> {
    let content: Vec<(WindowRect, Mode)> = plan
        .steps
        .iter()
        .filter(|s| s.mode != RefreshMode::Du)
        .map(|s| {
            (
                window_rect(s.area),
                partial_settings::two_pass_grey().mode(),
            )
        })
        .collect();
    let du_only: Vec<(WindowRect, Mode)> = plan
        .steps
        .iter()
        .filter(|s| s.mode == RefreshMode::Du)
        .map(|s| (window_rect(s.area), Mode::DU))
        .collect();
    let mut load_ms = 0u128;
    let mut waveform_ms = 0u128;
    let mut step_no = 0usize;
    if !content.is_empty() {
        let clear: Vec<(WindowRect, Mode)> = content.iter().map(|(r, _)| (*r, Mode::DU)).collect();
        let (load, wave) = run_clear_then_wait(driver, img_addr, &clear, step_no, path)?;
        step_no += clear.len();
        load_ms = load_ms.saturating_add(load);
        waveform_ms = waveform_ms.saturating_add(wave);
        let (load, wave) = run_parallel(driver, img_addr, src, &content, step_no, path)?;
        step_no += content.len();
        load_ms = load_ms.saturating_add(load);
        waveform_ms = waveform_ms.saturating_add(wave);
    }
    if !du_only.is_empty() {
        let (load, wave) = run_parallel(driver, img_addr, src, &du_only, step_no, path)?;
        load_ms = load_ms.saturating_add(load);
        waveform_ms = waveform_ms.saturating_add(wave);
    }
    Ok(ApplyTiming {
        load_ms,
        waveform_ms,
    })
}

fn apply_parallel(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    plan: &RefreshPlan,
    path: char,
) -> BootResult<ApplyTiming> {
    let areas: Vec<(WindowRect, Mode)> = plan
        .steps
        .iter()
        .map(|s| (window_rect(s.area), mode(s.mode)))
        .collect();
    let (load_ms, waveform_ms) = run_parallel(driver, img_addr, src, &areas, 0, path)?;
    Ok(ApplyTiming {
        load_ms,
        waveform_ms,
    })
}

fn run_parallel(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    areas: &[(WindowRect, Mode)],
    step_base: usize,
    path: char,
) -> BootResult<(u128, u128)> {
    if areas.is_empty() {
        return Ok((0, 0));
    }
    let load_start = Instant::now();
    let timing = driver.load_then_display_areas_esphome(img_addr, areas, src)?;
    let total_ms = load_start.elapsed().as_millis();
    let waveform_ms = u128::from(
        timing
            .busy_to_ms
            .saturating_sub(timing.busy_from_ms.unwrap_or(0)),
    );
    let load_ms = total_ms.saturating_sub(waveform_ms);
    log::info!("{}", boot_log::update_done(load_ms, bsp::SPI_DATA_HZ));
    for (i, (rect, mode)) in areas.iter().enumerate() {
        log_partial_step(PartialStep {
            step: step_base + i + 1,
            path,
            pass: 1,
            mode_index: mode.0,
            w: rect.w,
            h: rect.h,
            load_ms,
            lut_ms: u32::try_from(waveform_ms).unwrap_or(u32::MAX),
        });
    }
    Ok((load_ms, waveform_ms))
}

fn run_clear_then_wait(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    areas: &[(WindowRect, Mode)],
    step_base: usize,
    path: char,
) -> BootResult<(u128, u128)> {
    let load_start = Instant::now();
    let mut resolved = Vec::with_capacity(areas.len());
    for &(rect, _) in areas {
        let area = it8951_driver::window::aligned_area(rect.x, rect.y, rect.w, rect.h)?;
        driver.load_white_mirrored_esphome(img_addr, area)?;
        resolved.push((area, rect));
    }
    for &(area, _) in &resolved {
        driver.display_area(area.mirror_x(), Mode::DU)?;
    }
    let timing = driver.wait_display_done(Mode::DU)?;
    let total_ms = load_start.elapsed().as_millis();
    let waveform_ms = u128::from(
        timing
            .busy_to_ms
            .saturating_sub(timing.busy_from_ms.unwrap_or(0)),
    );
    let load_ms = total_ms.saturating_sub(waveform_ms);
    log::info!("{}", boot_log::update_done(load_ms, bsp::SPI_DATA_HZ));
    for (i, &(_, rect)) in resolved.iter().enumerate() {
        log_partial_step(PartialStep {
            step: step_base + i + 1,
            path,
            pass: 1,
            mode_index: 1,
            w: rect.w,
            h: rect.h,
            load_ms,
            lut_ms: u32::try_from(waveform_ms).unwrap_or(u32::MAX),
        });
    }
    Ok((load_ms, waveform_ms))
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
    let _ = driver.wait_display_done(Mode::INIT)?;
    log_partial_step(PartialStep {
        step: step_no,
        path,
        pass: 1,
        mode_index: 0,
        w: panel.w,
        h: panel.h,
        load_ms: start.elapsed().as_millis(),
        lut_ms: 0,
    });
    Ok(())
}

fn log_partial_step(s: PartialStep) {
    log::info!("{}", boot_log::refresh_step_partial(&s));
}

fn window_rect(area: Area) -> WindowRect {
    WindowRect::new(area.x, area.y, area.w, area.h)
}
