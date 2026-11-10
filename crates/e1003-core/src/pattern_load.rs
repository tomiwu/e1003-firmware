//! Host check that the test pattern load covers the panel (issue 101).
#[cfg(test)]
mod tests {
    use alloc::boxed::Box;
    use alloc::vec;
    use alloc::vec::Vec;

    use embedded_graphics_core::pixelcolor::GrayColor;
    use it8951_driver::display::{CMD_DPY_AREA, Mode};
    use it8951_driver::driver::It8951;
    use it8951_driver::image::{CMD_LD_IMG_AREA, CMD_LD_IMG_END};
    use it8951_driver::testing::{Event, RecordingBus};
    use it8951_driver::transport::Transport;
    use it8951_driver::{Area, PANEL_HEIGHT, PANEL_WIDTH};

    use crate::contract::Date;
    use crate::framebuffer::{FrameBuffer, HEIGHT, WIDTH};
    use crate::pattern::grey_bars;
    use crate::refresh_policy::{LocalTime, RefreshCounters, RefreshReason, refresh_plan};

    const W: usize = WIDTH as usize;
    const H: usize = HEIGHT as usize;

    /// One image load: the five `LD_IMG_AREA` arguments and the pixel words.
    struct Load {
        args: Vec<u16>,
        words: Vec<u16>,
    }

    fn boot_time() -> LocalTime {
        LocalTime {
            date: Date {
                year: 2000,
                month: 1,
                day: 1,
            },
            hour: 0,
            minute: 0,
        }
    }

    /// Runs the boot refresh of the test pattern on the mock bus and returns the events.
    fn run_pattern(fb: &FrameBuffer<Box<[u8]>>) -> Vec<Event> {
        let plan = refresh_plan(
            &[],
            &RefreshCounters::default(),
            RefreshReason::Boot,
            boot_time(),
            1,
        );
        assert_ne!(plan.steps.len(), 0);
        let bus = RecordingBus::new();
        let transport = Transport::new(bus.spi(), bus.cs(), bus.hrdy(), bus.delay(), 5);
        let mut driver = It8951::new(transport);
        for step in &plan.steps {
            let a = step.area;
            let area = Area::new(a.x, a.y, a.w, a.h).unwrap();
            driver
                .update_mirrored(0, area, fb.bytes(), Mode::GC16)
                .unwrap();
        }
        bus.events()
    }

    /// The five single-word writes that follow the command at `at`.
    fn five_arg_words_after(events: &[Event], at: usize) -> Vec<u16> {
        events[at + 1..at + 6]
            .iter()
            .map(|e| match e {
                Event::Write(w) if w.len() == 1 => w[0],
                other => panic!("expected one argument word, got {other:?}"),
            })
            .collect()
    }

    /// Splits the events into image loads. Only data writes are allowed between the
    /// arguments and `LD_IMG_END`.
    fn image_loads_from_events(events: &[Event]) -> Vec<Load> {
        let starts = events
            .iter()
            .enumerate()
            .filter(|(_, e)| **e == Event::Cmd(CMD_LD_IMG_AREA));
        starts
            .map(|(at, _)| {
                let end = at
                    + events[at..]
                        .iter()
                        .position(|e| *e == Event::Cmd(CMD_LD_IMG_END))
                        .unwrap();
                let words = events[at + 6..end]
                    .iter()
                    .flat_map(|e| match e {
                        Event::Write(w) => w.clone(),
                        other => panic!("unexpected event in the load: {other:?}"),
                    })
                    .collect();
                Load {
                    args: five_arg_words_after(events, at),
                    words,
                }
            })
            .collect()
    }

    /// Puts the words of one load on the panel and counts the loads of each pixel.
    ///
    /// Model: each word holds four pixels, read from the low nibble up (little endian flag).
    fn place(load: &Load, panel: &mut [u8], hits: &mut [u8]) {
        let [mode, x, y, w, h] = load.args[..] else {
            panic!("bad arguments");
        };
        assert_eq!(
            mode & 0x0100,
            0,
            "the mirrored load uses the little endian flag"
        );
        let (x, y, w, h) = (
            usize::from(x),
            usize::from(y),
            usize::from(w),
            usize::from(h),
        );
        assert_eq!(load.words.len() * 4, w * h, "the chunks cover the area");
        for (i, word) in load.words.iter().enumerate() {
            let pixel = i * 4;
            let row = y + pixel / w;
            let col = x + pixel % w;
            for k in 0..4 {
                let at = row * W + col + k;
                panel[at] = u8::try_from((word >> (4 * k)) & 0x0F).unwrap();
                hits[at] += 1;
            }
        }
    }

    /// The panel picture after all loads, and the load count of each pixel.
    fn panel_after(loads: &[Load]) -> (Vec<u8>, Vec<u8>) {
        let mut panel = vec![0xFF; W * H];
        let mut hits = vec![0; W * H];
        for load in loads {
            place(load, &mut panel, &mut hits);
        }
        (panel, hits)
    }

    fn pattern() -> FrameBuffer<Box<[u8]>> {
        let mut fb = FrameBuffer::new_boxed();
        grey_bars(&mut fb);
        fb
    }

    #[test]
    fn panel_size_is_the_frame_size() {
        assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (WIDTH, HEIGHT));
        assert_eq!((W, H), (1872, 1404));
    }

    #[test]
    fn test_pattern_load_covers_the_full_panel_without_gap() {
        let events = run_pattern(&pattern());
        let loads = image_loads_from_events(&events);
        assert_ne!(loads.len(), 0);
        let (_, hits) = panel_after(&loads);
        let missing = hits.iter().position(|n| *n != 1);
        assert_eq!(
            missing.map(|at| (at % W, at / W, hits[at])),
            None,
            "first pixel (x, y, loads) that does not have exactly one load"
        );
        let words: usize = loads.iter().map(|l| l.words.len()).sum();
        assert_eq!(words * 4, W * H);
    }

    #[test]
    fn test_pattern_display_area_is_the_full_panel() {
        let events = run_pattern(&pattern());
        let shows: Vec<Vec<u16>> = events
            .iter()
            .enumerate()
            .filter(|(_, e)| **e == Event::Cmd(CMD_DPY_AREA))
            .map(|(at, _)| five_arg_words_after(&events, at))
            .collect();
        assert_eq!(shows, vec![vec![0, 0, WIDTH, HEIGHT, Mode::GC16.0]]);
    }

    #[test]
    fn loaded_panel_is_the_mirrored_pattern() {
        let fb = pattern();
        let (panel, _) = panel_after(&image_loads_from_events(&run_pattern(&fb)));
        for y in 0..HEIGHT {
            for px in 0..WIDTH {
                let source = fb.pixel(WIDTH - 1 - px, y).unwrap().luma();
                let at = usize::from(y) * W + usize::from(px);
                assert_eq!(panel[at], source, "panel pixel {px}, {y}");
            }
        }
    }

    #[test]
    fn loaded_panel_has_a_black_frame_on_all_four_edges() {
        let (panel, _) = panel_after(&image_loads_from_events(&run_pattern(&pattern())));
        let top = &panel[..W];
        let bottom = &panel[(H - 1) * W..];
        assert!(
            top.iter().chain(bottom).all(|l| *l == 0),
            "top and bottom rows"
        );
        let left = (0..H).map(|y| panel[y * W]);
        let right = (0..H).map(|y| panel[y * W + W - 1]);
        assert!(left.chain(right).all(|l| l == 0), "left and right columns");
    }
}
