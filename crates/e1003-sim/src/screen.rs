//! The full screen (1872 x 1404) from the app state: the home screen of `e1003_core::home`, or
//! the payment list and the full QR card over the right column (UI spec v6.0, section 3).

use e1003_core::contract::{Data, DataSource, Date, Time};
use e1003_core::day_list::DayListView;
use e1003_core::framebuffer::FrameBuffer;
use e1003_core::home::Home;
use e1003_core::month_grid::MonthGridView;
use e1003_core::slot::{SlotInput, SlotState, SlotView};
use e1003_core::status::StatusIcons;

use crate::app::Overlay;

/// Battery charge on every simulated screen.
pub const BATTERY_PERCENT: u8 = 80;

/// What the screen shows. [`crate::app::App`] owns the values.
#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    /// The data of the month.
    pub data: &'a Data,
    /// Today.
    pub today: Date,
    /// Local time now.
    pub now: Time,
    /// The shown month.
    pub month: e1003_core::contract::Month,
    /// The shown day.
    pub selected: Date,
    /// Slot user state.
    pub slot: SlotState,
    /// List or card over the right column.
    pub overlay: Overlay,
}

impl Scene<'_> {
    /// The home view for this scene.
    #[must_use]
    pub fn home(&self) -> Home<'_> {
        Home {
            data: self.data,
            today: self.today,
            now: self.now,
            month: self.month,
            selected: self.selected,
            slot: self.slot,
            overlay: self.overlay,
            hold: 0,
            icons: StatusIcons {
                stale: self.data.stale,
                ..StatusIcons::default()
            },
            battery: Some(BATTERY_PERCENT),
            dot: true,
            source: DataSource::Fixture,
        }
    }

    /// The input of the slot view picker.
    #[must_use]
    pub fn slot_input(&self) -> SlotInput<'_> {
        self.home().slot_input()
    }

    /// The slot view now.
    #[must_use]
    pub fn view(&self) -> SlotView {
        self.home().view()
    }

    /// The month grid view.
    #[must_use]
    pub fn grid(&self) -> MonthGridView {
        self.home().grid()
    }

    /// The day list view.
    #[must_use]
    pub fn day_list(&self) -> DayListView<'_> {
        self.home().day_list()
    }

    /// Renders the whole screen on a new frame.
    #[must_use]
    pub fn render(&self) -> FrameBuffer<Box<[u8]>> {
        let home = self.home();
        let mut fb = FrameBuffer::new_boxed();
        home.draw_base(&mut fb);
        home.draw_main(&mut fb);
        fb
    }
}
