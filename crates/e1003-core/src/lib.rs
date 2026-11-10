//! Pure logic for the e1003 calendar screen. No I/O, no clock, no random.
//!
//! The crate uses `alloc`. The firmware puts the frame buffers in PSRAM.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod framebuffer;
pub mod text;

/// The calendar that an event comes from. The data contract sends one badge letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    /// Badge letter `M`.
    M,
    /// Badge letter `A`.
    A,
}

impl Child {
    /// Parses a badge letter from the data contract. Returns `None` for an unknown letter.
    #[must_use]
    pub fn from_badge(badge: &str) -> Option<Self> {
        match badge {
            "M" => Some(Self::M),
            "A" => Some(Self::A),
            _ => None,
        }
    }

    /// The badge letter that the screen shows.
    #[must_use]
    pub fn badge(self) -> char {
        match self {
            Self::M => 'M',
            Self::A => 'A',
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_badges_round_trip() {
        for c in [Child::M, Child::A] {
            let mut buf = [0u8; 4];
            let s = c.badge().encode_utf8(&mut buf);
            assert_eq!(Child::from_badge(s), Some(c));
        }
    }

    #[test]
    fn unknown_badges_are_rejected() {
        assert_eq!(Child::from_badge("T"), None);
        assert_eq!(Child::from_badge(""), None);
        assert_eq!(Child::from_badge("m"), None);
    }
}
