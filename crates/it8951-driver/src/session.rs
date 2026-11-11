//! Controller session across refreshes (issue 135). The firmware mirrors this state.

/// Whether the next refresh needs a full start or a wake command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Power on, reset and [`crate::driver::It8951::init`].
    Cold,
    /// [`crate::driver::It8951::sys_run`] only.
    Wake,
}

/// Tracks whether the controller finished a cold start in the idle loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Session {
    started: bool,
}

impl Session {
    /// The start kind when `will_refresh` is true. `None` when the refresh plan is empty.
    pub fn need_start(&mut self, will_refresh: bool) -> Option<Start> {
        if !will_refresh {
            return None;
        }
        if self.started {
            Some(Start::Wake)
        } else {
            self.started = true;
            Some(Start::Cold)
        }
    }

    /// Call before panel power off for deep sleep.
    pub fn power_down(&mut self) {
        self.started = false;
    }

    /// `true` after a cold start until [`Self::power_down`].
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.started
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::driver::{CMD_GET_DEV_INFO, CMD_SLEEP, CMD_SYS_RUN, DEV_INFO_WORDS, It8951};
    use crate::testing::{BusCs, BusDelay, BusHrdy, BusSpi, Event, MockError, RecordingBus};
    use crate::transport::Transport;
    use embedded_hal::digital::{ErrorType, OutputPin};

    type Drv<'a> = It8951<BusSpi<'a>, BusCs<'a>, BusHrdy<'a>, BusDelay<'a>>;

    fn info_words() -> [u16; DEV_INFO_WORDS] {
        let mut words = [0_u16; DEV_INFO_WORDS];
        words[..4].copy_from_slice(&[1872, 1404, 0x3456, 0x0012]);
        words
    }

    fn driver(bus: &RecordingBus) -> Drv<'_> {
        It8951::new(Transport::new(
            bus.spi(),
            bus.cs(),
            bus.hrdy(),
            bus.delay(),
            5,
        ))
    }

    #[derive(Default)]
    struct Rst {
        lows: u32,
    }

    impl ErrorType for Rst {
        type Error = MockError;
    }

    impl OutputPin for Rst {
        fn set_low(&mut self) -> Result<(), MockError> {
            self.lows += 1;
            Ok(())
        }

        fn set_high(&mut self) -> Result<(), MockError> {
            Ok(())
        }
    }

    fn cold_start<'a>(bus: &'a RecordingBus, rst: &mut Rst) -> Drv<'a> {
        bus.script_reads(&info_words());
        bus.script_hrdy(&[false, true]);
        let mut d = driver(bus);
        d.reset(rst, &mut bus.delay()).unwrap();
        d.init().unwrap();
        d
    }

    fn wake(bus: &RecordingBus) -> Drv<'_> {
        let mut d = driver(bus);
        d.sys_run().unwrap();
        d
    }

    fn count_cmd(bus: &RecordingBus, cmd: u16) -> usize {
        bus.events()
            .iter()
            .filter(|e| matches!(e, Event::Cmd(c) if *c == cmd))
            .count()
    }

    #[test]
    fn session_tracks_cold_then_wake() {
        let mut session = Session::default();
        assert_eq!(session.need_start(false), None);
        assert_eq!(session.need_start(true), Some(Start::Cold));
        assert!(session.is_started());
        assert_eq!(session.need_start(true), Some(Start::Wake));
        session.power_down();
        assert!(!session.is_started());
        assert_eq!(session.need_start(true), Some(Start::Cold));
    }

    #[test]
    fn two_refreshes_send_one_reset_and_one_init() {
        let bus = RecordingBus::new();
        let mut rst = Rst::default();
        let mut session = Session::default();

        match session.need_start(true).unwrap() {
            Start::Cold => {
                let mut d = cold_start(&bus, &mut rst);
                d.sleep().unwrap();
            }
            Start::Wake => panic!("first refresh is cold"),
        }

        match session.need_start(true).unwrap() {
            Start::Wake => {
                let mut d = wake(&bus);
                d.sleep().unwrap();
            }
            Start::Cold => panic!("second refresh is wake"),
        }

        assert_eq!(rst.lows, 1, "one reset pulse train");
        assert_eq!(count_cmd(&bus, CMD_GET_DEV_INFO), 1, "one init");
        assert_eq!(count_cmd(&bus, CMD_SYS_RUN), 2, "init plus wake");
        assert_eq!(count_cmd(&bus, CMD_SLEEP), 2, "sleep after each refresh");
    }
}
