pub mod collapsed;
mod due_payment;
mod nav;
mod tap;
#[cfg(test)]
mod tests;
mod weather;

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use embedded_graphics_core::Pixel;
use embedded_graphics_core::draw_target::DrawTarget;
use embedded_graphics_core::geometry::Point;
use embedded_graphics_core::pixelcolor::{Gray4, GrayColor};

use crate::clock::{self, DateTime};
use crate::contract::{Data, DataSource, Date, Month, Payment, Time};
use crate::day_list::DayListView;
use crate::dress::draw_dress;
use crate::dress::{dress_for_day, has_dress_for_day};
use crate::framebuffer::FrameBuffer;
use crate::idle_dot::draw_dot;
use crate::layout::{self, Rect, RightColumnLayout};
use crate::meteogram::draw_meteogram;
use crate::month_grid::MonthGridView;
use crate::payment_list::{self, Overlay, draw_full_card_with, draw_list};
use crate::power::Wake;
use crate::refresh_policy::LocalTime;
use crate::slot::{
    LowerWidgetResetReason, LowerWidgetView, RotationStep, SlotInput, SlotState, SlotView,
    draw_slot, rotation_step, slot_view,
};
use crate::status::{
    AppState, StatusIcons, StatusInput, chips, draw_status, fnv1a_from, state_hash, status_icons,
};

pub use due_payment::due_payment;
pub use nav::{Action, Change, Mark, ViewState, apply_mark, area, grid_cell, press_hash};
pub use tap::TapScope;
pub use tap::feedback_areas;
pub use weather::{
    WeatherBlockLog, WeatherMode, draw_weather_block, weather_mode, weather_mode_for_data,
};

const DIVIDER: Gray4 = Gray4::new(10);

struct ListLayout<'a> {
    view: DayListView<'a>,
    timed: usize,
    col: RightColumnLayout,
}

/// What the home screen shows. The caller owns the values.
#[derive(Debug, Clone, Copy)]
pub struct Home<'a> {
    pub data: &'a Data,
    pub today: Date,
    pub now: Time,
    pub month: Month,
    pub selected: Date,
    pub slot: SlotState,
    pub overlay: Overlay,
    pub hold: u8,
    pub icons: StatusIcons,
    pub battery: Option<u8>,
    pub dot: bool,
    pub source: DataSource,
}

/// What a wake needs to build the home screen.
#[derive(Debug, Clone, Copy)]
pub struct BootView {
    pub utc: DateTime,
    pub last_good: u64,
    pub offline: bool,
    pub dot: bool,
    pub battery: Option<u8>,
}

impl<'a> Home<'a> {
    /// The home screen of a wake: today is selected, the slot in its default state.
    /// No battery icon shows when `view.battery` is `None`.
    #[must_use]
    pub fn at_boot(data: &'a Data, view: &BootView) -> Self {
        let local = clock::to_local(view.utc);
        let age = clock::to_unix(view.utc).saturating_sub(view.last_good);
        let mut icons = status_icons(StatusInput {
            offline: view.offline,
            data_age_s: Some(i64::try_from(age).unwrap_or(i64::MAX)),
            battery: view.battery,
        });
        icons.stale |= data.stale;
        Self {
            data,
            today: local.date,
            now: local.time,
            month: local.date.month(),
            selected: local.date,
            slot: SlotState::default(),
            overlay: Overlay::None,
            hold: 0,
            icons,
            battery: view.battery,
            dot: view.dot,
            source: DataSource::Live,
        }
    }

    /// The hash of what the screen shows (the dot is not in it). `data_hash` is the hash of
    /// the body of the data. The slot state, the overlay, the hold and the payment statuses
    /// are in it: a local mark changes the screen, not the body.
    #[must_use]
    pub fn state_hash(&self, data_hash: u64) -> u64 {
        fnv1a_from(self.base_hash(data_hash), &self.local_bytes())
    }

    fn local_bytes(&self) -> Vec<u8> {
        let (kind, at) = match self.overlay {
            Overlay::None => (0, 0),
            Overlay::List { page } => (1, page),
            Overlay::Card { index } => (2, index),
        };
        let flags = self.lower_view() as u8;
        let mut bytes = vec![kind, flags, self.hold];
        bytes.extend(at.to_le_bytes());
        bytes.extend(self.payments().iter().map(|p| p.status as u8));
        bytes.push(self.now.hour);
        bytes.push(self.now.minute);
        bytes.push(self.weather_block_mode() as u8);
        bytes
    }

    fn base_hash(&self, data_hash: u64) -> u64 {
        state_hash(&AppState {
            month: self.month,
            today: self.today,
            selected: self.selected,
            data_hash,
            icons: self.icons,
            battery: self.battery,
        })
    }

    /// The payments of the contract.
    #[must_use]
    pub fn payments(&self) -> &'a [Payment] {
        self.data
            .widgets
            .as_ref()
            .and_then(|w| w.payments.as_deref())
            .unwrap_or(&[])
    }

    /// The input of the slot view picker.
    #[must_use]
    pub fn slot_input(&self) -> SlotInput<'a> {
        SlotInput {
            today: self.today,
            payments: self.payments(),
            quote: self.data.widgets.as_ref().and_then(|w| w.quote.as_ref()),
            has_weather: !self.data.weather_hourly.is_empty(),
            has_dress: has_dress_for_day(
                self.data.dress.as_ref(),
                self.today,
                &self.data.weather_hourly,
                self.now,
                self.data.weather_now,
            ),
            hide_due_card: self.due_payment().is_some(),
            source: self.source,
            qr: crate::slot::QrSource::Gated {
                data: self.data,
                gate: self.qr_gate(),
            },

            rotation: self.rotation(),
        }
    }

    /// The morning rotation step now (issue 330), `None` outside the windows.
    #[must_use]
    pub fn rotation(&self) -> Option<RotationStep<'a>> {
        let now = LocalTime {
            date: self.today,
            hour: self.now.hour,
            minute: self.now.minute,
        };
        rotation_step(now, &self.data.info_slot_schedule)
    }

    /// The lower widget on the screen, for the chips and the split. In a rotation step it is
    /// the shown widget; outside it is the choice of the user.
    #[must_use]
    pub fn lower_view(&self) -> LowerWidgetView {
        let input = self.slot_input();
        if input.rotation.is_none() {
            return self.slot.choice(None).unwrap_or_default();
        }
        match slot_view(&input, self.slot) {
            SlotView::Clothes => LowerWidgetView::Clothes,
            SlotView::Weather => LowerWidgetView::Meteogram,
            _ => LowerWidgetView::Quote,
        }
    }

    /// The slot state after a lower-widget tap, or `None` when the tap changes nothing. The
    /// tap starts from the shown widget. In a rotation step the choice holds for that step.
    #[must_use]
    pub fn lower_tap(
        &self,
        apply: impl FnOnce(&mut SlotState, &SlotInput<'_>) -> bool,
    ) -> Option<SlotState> {
        let input = self.slot_input();
        let mut slot = SlotState {
            lower: self.lower_view(),
            step: None,
        };
        apply(&mut slot, &input).then_some(SlotState {
            step: input.rotation.map(|r| r.start),
            ..slot
        })
    }

    /// The slot view now.
    #[must_use]
    pub fn view(&self) -> SlotView {
        slot_view(&self.slot_input(), self.slot)
    }

    /// Puts the lower widget back on the quote before a fetch paint (issue 190).
    ///
    /// Returns the log reason when the view changed on a timer or power-on wake.
    #[must_use]
    pub fn reset_lower_widget_on_fetch(&mut self, wake: Wake) -> Option<LowerWidgetResetReason> {
        let (reason, log) = match wake {
            Wake::Timer => (LowerWidgetResetReason::TimerRefresh, true),
            Wake::PowerOn => (LowerWidgetResetReason::Boot, true),
            _ => (LowerWidgetResetReason::Tap, false),
        };
        if !self.slot.reset_lower_to_quote(reason) {
            return None;
        }
        log.then_some(reason)
    }

    /// The payment that collapses the left column, if any.
    #[must_use]
    pub fn due_payment(&self) -> Option<&'a Payment> {
        due_payment::due_payment(self.payments(), self.today)
    }

    /// True when the payment cards show the local skip and paid buttons. Only fixture and
    /// demo data shows them. Live payments are confirmed only on the dashboard or in Telegram.
    #[must_use]
    pub fn local_buttons(&self) -> bool {
        self.source == DataSource::Fixture
    }

    /// The gate that decides if a payment QR may be drawn.
    #[must_use]
    pub fn qr_gate(&self) -> crate::payment_qr::QrGate {
        crate::payment_qr::gate(
            self.data,
            self.source,
            self.icons.stale,
            self.icons.offline,
            self.today,
            self.now,
        )
    }

    /// The payment of the left column with the QR that belongs to it (default display rule).
    #[must_use]
    pub fn shown_due_payment(&self) -> Option<alloc::borrow::Cow<'a, Payment>> {
        crate::payment_qr::default_payment(self.data, self.payments(), self.today, &self.qr_gate())
    }

    /// The month grid view.
    #[must_use]
    pub fn grid(&self) -> MonthGridView {
        self.build_grid(self.due_payment().is_some())
    }

    fn build_grid(&self, collapsed: bool) -> MonthGridView {
        let grid = MonthGridView::new(self.month, self.today, self.selected);
        if collapsed {
            grid.with_week_of(self.selected)
        } else {
            grid
        }
    }

    fn day_list_for_selected_day(&self) -> DayListView<'a> {
        DayListView::new(self.selected, self.today, self.now, &self.data.events)
    }

    fn selected_event_count(&self) -> usize {
        let view = self.day_list_for_selected_day();
        let (all_day, timed) = view.rows();
        all_day.len() + timed.len()
    }

    /// The 2/3 or 3/4 split of the right column for the selected day.
    #[must_use]
    pub fn right_column_layout(&self) -> RightColumnLayout {
        layout::right_column_layout(
            self.selected_event_count(),
            self.lower_view().is_weather_view(),
        )
    }

    fn list_layout(&self) -> ListLayout<'a> {
        let base = self.day_list_for_selected_day();
        let (all_day, timed) = base.rows();
        let col = layout::right_column_layout(
            all_day.len() + timed.len(),
            self.lower_view().is_weather_view(),
        );
        let view = base.list_bottom(col.list.y + col.list.h);
        let (_all_day, timed) = view.rows();
        ListLayout {
            view,
            timed: timed.len(),
            col,
        }
    }

    /// Content rectangle of the lower widget (quote, payment views).
    #[must_use]
    pub fn slot_content(&self) -> Rect {
        layout::slot_content_rect(self.right_column_layout().lower)
    }

    /// The day list view.
    #[must_use]
    pub fn day_list(&self) -> DayListView<'a> {
        self.list_layout().view
    }

    /// The weather block mode for the current day list. The inline block stays hidden; weather
    /// uses the slot chart (issue #174).
    #[must_use]
    pub fn weather_block_mode(&self) -> WeatherMode {
        WeatherMode::Hidden
    }

    /// Values for the `weather block:` log line.
    #[must_use]
    pub fn weather_block_log(&self) -> WeatherBlockLog {
        let layout = self.list_layout();
        WeatherBlockLog {
            mode: WeatherMode::Hidden,
            timed: layout.timed,
        }
    }

    /// Renders the whole home screen on a new frame.
    #[must_use]
    pub fn render(&self) -> FrameBuffer<Box<[u8]>> {
        let mut fb = FrameBuffer::new_boxed();
        self.draw_base(&mut fb);
        self.draw_main(&mut fb);
        fb
    }

    /// Clears the frame, then paints the left column and the chrome.
    pub fn draw_base<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let _ = fb.clear(Gray4::WHITE);
        let due = self.shown_due_payment();
        let collapsed = due.is_some();
        if collapsed {
            log::info!("calendar: collapsed");
        } else {
            log::info!("calendar: full-month");
        }
        let grid = self.build_grid(collapsed);
        grid.draw(fb);
        if let Some(pay) = due {
            collapsed::draw(fb, &pay, self.selected, self.today, true, self.source);
        }
        self.draw_chrome(fb);
    }

    /// The top bar, the divider, the dot, the view chips and the status icons.
    pub fn draw_chrome<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        let _ = fb.fill_solid(&Rect::new(680, 114, 2, 1290).rectangle(), DIVIDER);
        let _ = fb.fill_solid(&Rect::new(682, 110, 1190, 4).rectangle(), Gray4::BLACK);
        draw_dot(fb, self.dot);
        let has_hourly = !self.data.weather_hourly.is_empty();
        chips::draw(fb, self.data.weather_now, has_hourly, self.lower_view());
        draw_status(fb, self.icons, self.battery);
    }

    /// The QR code on the screen, as [`crate::qr::QrMatrix::fingerprint`]. `None` when no
    /// code is shown. The first showing of a new code needs a full refresh.
    #[must_use]
    pub fn qr_hash(&self) -> Option<u64> {
        if let Some(m) = self
            .shown_due_payment()
            .and_then(|p| p.qr_matrix(self.source))
        {
            return Some(m.fingerprint());
        }
        let payment = self.opened_card_payment();
        let shown = self.opened_with_qr(payment?);
        shown.qr_matrix(self.source).map(|m| m.fingerprint())
    }

    /// The payment of the opened card: the 07c card, or the slot payment card.
    fn opened_card_payment(&self) -> Option<&'a Payment> {
        match self.overlay {
            Overlay::List { .. } => None,
            Overlay::Card { index } => payment_list::ordered(self.payments(), self.today)
                .get(index)
                .copied(),
            Overlay::None => self.slot_card_payment(),
        }
    }

    /// The payment of the slot payment card, if the slot shows one.
    fn slot_card_payment(&self) -> Option<&'a Payment> {
        match self.view() {
            SlotView::PaymentCard(i) => self.payments().get(i),
            _ => None,
        }
    }

    /// The opened payment `p` with the QR that belongs to it, or with no QR.
    #[must_use]
    pub fn opened_with_qr(&self, p: &Payment) -> Payment {
        crate::payment_qr::opened_payment(
            self.data,
            self.payments(),
            p,
            self.today,
            &self.qr_gate(),
        )
    }

    /// The right column: the day list and the info slot, or the payment list or card.
    pub fn draw_main<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        self.draw_main_marked(fb, &mut |_| {});
    }

    /// [`Self::draw_main`] that calls `mark` after the day list and after the lower widget.
    /// The firmware times the parts with it (issue 231). A payment overlay marks both parts
    /// at its end.
    pub fn draw_main_marked<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        mark: &mut dyn FnMut(DrawPart),
    ) {
        if self.overlay == Overlay::None {
            self.draw_right(fb, mark);
        } else {
            self.draw_overlay(fb);
            mark(DrawPart::List);
        }
        mark(DrawPart::Lower);
    }

    fn draw_overlay<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>) {
        match self.overlay {
            Overlay::None => {}
            Overlay::List { page } => draw_list(fb, self.payments(), self.today, page),
            Overlay::Card { index } => {
                let list = payment_list::ordered(self.payments(), self.today);
                if let Some(p) = list.get(index) {
                    let shown = self.opened_with_qr(p);
                    draw_full_card_with(
                        fb,
                        &shown,
                        self.today,
                        self.hold,
                        self.source,
                        self.local_buttons(),
                    );
                }
            }
        }
    }

    fn draw_right<B: AsRef<[u8]> + AsMut<[u8]>>(
        &self,
        fb: &mut FrameBuffer<B>,
        mark: &mut dyn FnMut(DrawPart),
    ) {
        let list = self.list_layout();
        let col = list.col;
        let day_view = list.view;
        let fit = day_view.fit();
        let (all_day, timed) = day_view.rows();
        let shown = fit.shown + all_day.len();
        let total = all_day.len() + timed.len();
        log::info!(
            "day list: {shown}/{total} events, split {}, threshold {}",
            col.split.label(),
            layout::DENSE_SPLIT_EVENT_THRESHOLD
        );
        log::info!("{}", fit.log_line());
        log::info!("{}", fit.all_day_log_line(all_day.len()));
        let split_reason = layout::split_reason(total, self.lower_view().is_weather_view());
        log::info!("{}", layout::split_log_line(split_reason));
        // Issue 229: wipe prior split pixels before a partial redraw.
        let _ = fb.fill_solid(&layout::RIGHT_COLUMN_STACK.rectangle(), Gray4::WHITE);
        day_view.draw(fb);
        mark(DrawPart::List);
        self.draw_lower(fb, col.lower);
    }

    fn draw_lower<B: AsRef<[u8]> + AsMut<[u8]>>(&self, fb: &mut FrameBuffer<B>, lower: Rect) {
        let slot_area = layout::slot_content_rect(lower);
        let slot_view = self.view();
        draw_slot(fb, slot_view, &self.slot_input(), self.hold, lower);
        match slot_view {
            SlotView::Clothes => {
                if let Some(dress) = dress_for_day(
                    self.data.dress.as_ref(),
                    self.today,
                    &self.data.weather_hourly,
                    self.now,
                    self.data.weather_now,
                ) {
                    draw_dress(fb, &dress, slot_area);
                }
            }
            SlotView::Weather => {
                draw_meteogram(fb, &self.data.weather_hourly, slot_area);
            }
            _ => {}
        }
    }
}

/// A part of the home screen draw, for the timing log of a tap (issues 231, 236).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawPart {
    Chrome,
    List,
    Lower,
}

/// Swaps black and white in the rectangle (the active weather button, spec 3.1, and a pressed
/// control).
pub fn invert<B: AsRef<[u8]> + AsMut<[u8]>>(fb: &mut FrameBuffer<B>, area: Rect) {
    let pixels: Vec<Pixel<Gray4>> = (area.y..area.y + area.h)
        .flat_map(|y| (area.x..area.x + area.w).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let level = fb.pixel(u16::try_from(x).ok()?, u16::try_from(y).ok()?)?;
            Some(Pixel(Point::new(x, y), Gray4::new(15 - level.luma())))
        })
        .collect();
    let _ = fb.draw_iter(pixels);
}
