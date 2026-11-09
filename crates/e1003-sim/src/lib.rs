//! Host simulator helpers. Issue 009 adds PNG snapshots.

/// Converts a 4-bit grey level (0 = black, 15 = white) to an 8-bit grey value.
/// Levels above 15 are clamped to white.
#[must_use]
pub fn gray4_to_gray8(level: u8) -> u8 {
    level.min(15) * 17
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_map_to_full_range() {
        assert_eq!(gray4_to_gray8(0), 0);
        assert_eq!(gray4_to_gray8(8), 136);
        assert_eq!(gray4_to_gray8(15), 255);
    }

    #[test]
    fn high_levels_are_clamped() {
        assert_eq!(gray4_to_gray8(16), 255);
        assert_eq!(gray4_to_gray8(u8::MAX), 255);
    }
}
