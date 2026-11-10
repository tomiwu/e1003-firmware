//! Applies a core refresh plan with the IT8951 driver (issue 024, ADR 0004).
//! No policy here: the plan from `refresh_policy::refresh_plan` decides the areas and modes.

use e1003_core::framebuffer::{Area, Frames};
use e1003_core::refresh_policy::{RefreshMode, RefreshPlan};
use it8951_driver::display::Mode;
use it8951_driver::image::{Endian, Rotation};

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
/// the back frame area. The driver waits for each refresh before the next step, then sleeps.
/// After the steps, the damage areas go into the front frame.
///
/// # Errors
/// The first driver error. The front frame is not changed then.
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
            driver.load_area(
                img_addr,
                a,
                frames.back.bytes(),
                Endian::Big,
                Rotation::Rot0,
            )?;
        }
        driver.display_area(a, mode(step.mode))?;
        driver.wait_display_done()?;
    }
    driver.finish()?;
    frames.commit(damage);
    Ok(())
}
