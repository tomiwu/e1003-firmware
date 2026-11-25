use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan, Step, display_steps};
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
    /// Bus settle delay of the loads, in microseconds (issue 268).
    pub settle_load_us: u64,
    /// The end of the DU step on the tapped area of a tap plan (issue 318).
    pub first_done: Option<Instant>,
}

impl ApplyTiming {
    fn saturating_add(self, other: Self) -> Self {
        Self {
            load_ms: self.load_ms.saturating_add(other.load_ms),
            waveform_ms: self.waveform_ms.saturating_add(other.waveform_ms),
            settle_load_us: self.settle_load_us.saturating_add(other.settle_load_us),
            first_done: self.first_done.or(other.first_done),
        }
    }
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
    let timing = if has_init(plan) || is_staged(plan) {
        apply_staged(driver, img_addr, frames.back.bytes(), plan, path)?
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

/// A tap plan (issue 318): DU on the tapped areas, then another waveform on the rest. Each
/// waveform group is loaded and shown before the next group is loaded.
fn is_staged(plan: &RefreshPlan) -> bool {
    let du = plan.steps.iter().any(|s| s.mode == RefreshMode::Du);
    du && plan.steps.iter().any(|s| s.mode != RefreshMode::Du)
}

fn apply_staged(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    plan: &RefreshPlan,
    path: char,
) -> BootResult<ApplyTiming> {
    let mut step_no = 0usize;
    let mut timing = ApplyTiming::default();
    let mut rest = plan.steps.as_slice();
    while let Some(first) = rest.first() {
        if first.mode == RefreshMode::Init {
            step_no += 1;
            show_init(driver, first.area, step_no, path)?;
            rest = rest.get(1..).unwrap_or_default();
            continue;
        }
        let len = rest.iter().take_while(|s| s.mode == first.mode).count();
        let (group, tail) = rest.split_at(len);
        let tapped = step_no == 0 && first.mode == RefreshMode::Du;
        let loads = driver_areas(group);
        let done = run_parallel(driver, img_addr, src, Batch::same(&loads), step_no, path)?;
        step_no += loads.len();
        let first_done = tapped.then(Instant::now);
        timing = timing.saturating_add(ApplyTiming { first_done, ..done });
        rest = tail;
    }
    Ok(timing)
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
    let mut timing = ApplyTiming::default();
    let mut step_no = 0usize;
    if !content.is_empty() {
        let clear: Vec<(WindowRect, Mode)> = content.iter().map(|(r, _)| (*r, Mode::DU)).collect();
        timing = timing.saturating_add(run_clear_then_wait(
            driver, img_addr, &clear, step_no, path,
        )?);
        step_no += clear.len();
        timing = timing.saturating_add(run_parallel(
            driver,
            img_addr,
            src,
            Batch::same(&content),
            step_no,
            path,
        )?);
        step_no += content.len();
    }
    if !du_only.is_empty() {
        timing = timing.saturating_add(run_parallel(
            driver,
            img_addr,
            src,
            Batch::same(&du_only),
            step_no,
            path,
        )?);
    }
    Ok(timing)
}

fn apply_parallel(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    plan: &RefreshPlan,
    path: char,
) -> BootResult<ApplyTiming> {
    let loads = driver_areas(&plan.steps);
    let shows = driver_areas(&display_steps(&plan.steps));
    let batch = Batch {
        loads: &loads,
        shows: &shows,
    };
    run_parallel(driver, img_addr, src, batch, 0, path)
}

fn driver_areas(steps: &[Step]) -> Vec<(WindowRect, Mode)> {
    steps
        .iter()
        .map(|s| (window_rect(s.area), mode(s.mode)))
        .collect()
}

#[derive(Clone, Copy)]
struct Batch<'a> {
    loads: &'a [(WindowRect, Mode)],
    shows: &'a [(WindowRect, Mode)],
}

impl<'a> Batch<'a> {
    /// A batch that shows each loaded area on its own.
    fn same(areas: &'a [(WindowRect, Mode)]) -> Self {
        Self {
            loads: areas,
            shows: areas,
        }
    }
}

fn run_parallel(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    src: &[u8],
    batch: Batch<'_>,
    step_base: usize,
    path: char,
) -> BootResult<ApplyTiming> {
    if batch.loads.is_empty() {
        return Ok(ApplyTiming::default());
    }
    let load_start = Instant::now();
    let settle_start = driver.bus_settle_total_us();
    driver.load_areas_esphome(img_addr, batch.loads, src)?;
    let data_ms = load_start.elapsed().as_millis();
    let settle_load_us = driver.bus_settle_total_us().saturating_sub(settle_start);
    let lut = driver.display_areas_esphome(batch.shows)?;
    let timing = split_load_and_wave(load_start, lut, settle_load_us);
    let display_ms = load_start.elapsed().as_millis().saturating_sub(data_ms);
    log::info!(
        "{}",
        boot_log::tap_load_parts(
            batch.loads.len(),
            area_bytes(batch.loads),
            data_ms,
            display_ms
        )
    );
    let shown: Vec<(u16, u16, u16)> = batch
        .shows
        .iter()
        .map(|(rect, mode)| (rect.w, rect.h, mode.0))
        .collect();
    log::info!("{}", boot_log::tap_display(batch.loads.len(), &shown));
    log_batch_steps(timing, step_base, path, shown);
    Ok(timing)
}

fn area_bytes(areas: &[(WindowRect, Mode)]) -> usize {
    areas
        .iter()
        .map(|(rect, _)| usize::from(rect.w) / 2 * usize::from(rect.h))
        .sum()
}

fn run_clear_then_wait(
    driver: &mut Driver<'_, '_>,
    img_addr: u32,
    areas: &[(WindowRect, Mode)],
    step_base: usize,
    path: char,
) -> BootResult<ApplyTiming> {
    let load_start = Instant::now();
    let settle_start = driver.bus_settle_total_us();
    let mut resolved = Vec::with_capacity(areas.len());
    for &(rect, _) in areas {
        let area = it8951_driver::window::aligned_area(rect.x, rect.y, rect.w, rect.h)?;
        driver.load_white_mirrored_esphome(img_addr, area)?;
        resolved.push((area, rect));
    }
    let settle_load_us = driver.bus_settle_total_us().saturating_sub(settle_start);
    for &(area, _) in &resolved {
        driver.display_area(area.mirror_x(), Mode::DU)?;
    }
    let lut = driver.wait_display_done(Mode::DU)?;
    let timing = split_load_and_wave(load_start, lut, settle_load_us);
    log_batch_steps(
        timing,
        step_base,
        path,
        resolved.iter().map(|(_, rect)| (rect.w, rect.h, 1u16)),
    );
    Ok(timing)
}

fn split_load_and_wave(
    load_start: Instant,
    lut: it8951_driver::power::LutTiming,
    settle_load_us: u64,
) -> ApplyTiming {
    let total_ms = load_start.elapsed().as_millis();
    let waveform_ms = u128::from(lut.busy_to_ms.saturating_sub(lut.busy_from_ms.unwrap_or(0)));
    let load_ms = total_ms.saturating_sub(waveform_ms);
    log::info!("{}", boot_log::update_done(load_ms, bsp::SPI_DATA_HZ));
    ApplyTiming {
        load_ms,
        waveform_ms,
        settle_load_us,
        first_done: None,
    }
}

fn log_batch_steps(
    timing: ApplyTiming,
    step_base: usize,
    path: char,
    areas: impl IntoIterator<Item = (u16, u16, u16)>,
) {
    let lut_ms = u32::try_from(timing.waveform_ms).unwrap_or(u32::MAX);
    for (i, (w, h, mode_index)) in areas.into_iter().enumerate() {
        log_partial_step(PartialStep {
            step: step_base + i + 1,
            path,
            pass: 1,
            mode_index,
            w,
            h,
            load_ms: timing.load_ms,
            lut_ms,
        });
    }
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
