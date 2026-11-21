//! Voice ask (PRD `docs/prd/voice-ask.md`, ADR 0010). Pure code; the firmware does the I/O.

pub mod answer;
pub mod client;
pub mod contract;
pub mod screens;
pub mod session;
pub mod stop_rule;
pub mod vad;
