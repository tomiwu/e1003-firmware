//! Pure logic for the e1003 calendar screen. No I/O, no clock, no random.
//!
//! The crate uses `alloc`. The firmware puts the frame buffers in PSRAM.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod ask;
pub mod calendar;
pub mod clock;
pub mod contract;
pub mod day_list;
pub mod dress;
pub mod event_status;
pub mod fetch;
pub mod framebuffer;
pub mod home;
pub mod icons;
pub mod idle_dot;
pub mod input;
pub mod layout;
pub mod meteogram;
pub mod mic_test;
pub mod month_grid;
pub mod offline_screen;
pub mod ota;
pub mod overdue_label;
pub mod panel_session;
pub mod pattern;
#[cfg(test)]
mod pattern_load;
pub mod payment_list;
pub mod payment_qr;
pub mod power;
pub mod qr;
pub mod refresh_policy;
pub mod slot;
pub mod status;
pub mod test_tag;
pub mod text;
pub mod time_source;
pub mod weather_now;

pub use contract::Child;
