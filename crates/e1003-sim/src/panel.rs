//! The simulated e-ink panel with partial-refresh residue: a partial refresh changes only
//! its rectangles. All other pixels keep the content of the earlier frame.

use e1003_core::framebuffer::{Area, FrameBuffer, Frames};

use crate::app::{App, Refresh, Tap};
use crate::screen::Scene;

/// The panel and the frame for the next render.
#[derive(Debug)]
pub struct Panel {
    frames: Frames<Box<[u8]>>,
}

impl Panel {
    /// A white panel.
    #[must_use]
    pub fn new() -> Self {
        let mut front = FrameBuffer::new_boxed();
        let _ = embedded_graphics_core::draw_target::DrawTarget::clear(
            &mut front,
            embedded_graphics_core::pixelcolor::Gray4::new(15),
        );
        Self {
            frames: Frames {
                front,
                back: FrameBuffer::new_boxed(),
            },
        }
    }

    /// Shows the frame: a full refresh writes all pixels, a partial refresh only the areas.
    pub fn show(&mut self, frame: FrameBuffer<Box<[u8]>>, refresh: &Refresh) {
        self.frames.back = frame;
        match refresh {
            Refresh::Full => self.frames.commit(&[Area::FULL]),
            Refresh::Partial(areas) => self.frames.commit(areas),
        }
    }

    /// What the panel shows now.
    #[must_use]
    pub fn shown(&self) -> &FrameBuffer<Box<[u8]>> {
        &self.frames.front
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new()
    }
}

/// One step of a tap script.
#[derive(Debug)]
pub struct Step {
    /// The refresh of the step. `None` when the touch did nothing.
    pub refresh: Option<Refresh>,
    /// What the panel shows after the step, with the residue.
    pub panel: FrameBuffer<Box<[u8]>>,
    /// A full render of the state after the step.
    pub full: FrameBuffer<Box<[u8]>>,
}

impl Step {
    /// True when the panel with residue equals the full render.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.panel.bytes() == self.full.bytes()
    }
}

/// Runs a tap script. The first frame is a full refresh. Each touch gives one [`Step`].
#[must_use]
pub fn run_script(mut app: App, taps: &[Tap]) -> (Step, Vec<Step>) {
    let mut panel = Panel::new();
    let first = Scene::render(&app.scene());
    panel.show(clone_frame(&first), &Refresh::Full);
    let start = Step {
        refresh: Some(Refresh::Full),
        panel: clone_frame(panel.shown()),
        full: first,
    };
    let mut steps = Vec::new();
    for tap in taps {
        let refresh = app.tap(*tap);
        let full = app.scene().render();
        if let Some(r) = &refresh {
            panel.show(clone_frame(&full), r);
        }
        steps.push(Step {
            refresh,
            panel: clone_frame(panel.shown()),
            full,
        });
    }
    (start, steps)
}

fn clone_frame(fb: &FrameBuffer<Box<[u8]>>) -> FrameBuffer<Box<[u8]>> {
    FrameBuffer::new(fb.bytes().to_vec().into_boxed_slice()).expect("a frame keeps its size")
}
