//! Build-time partial refresh path (issue 212).
use it8951_driver::partial::PartialGrey;

/// `esphome` (variant A) or `two-pass` (variant B).
pub const PARTIAL_PATH: &str = match option_env!("E1003_PARTIAL") {
    Some(v) => v,
    None => "esphome",
};

/// Boot log line: `partial path: esphome|two-pass`.
#[must_use]
pub fn boot_line() -> String {
    format!("partial path: {PARTIAL_PATH}")
}

/// True for variant B (`E1003_PARTIAL=two-pass`).
#[must_use]
pub fn is_two_pass() -> bool {
    PARTIAL_PATH.eq_ignore_ascii_case("two-pass")
}

/// Log letter for the active path: `A` (esphome) or `B` (two-pass).
#[must_use]
pub fn path_letter() -> char {
    if is_two_pass() { 'B' } else { 'A' }
}

/// Grey waveform for variant B pass 2 (`E1003_PARTIAL_GREY`, default index 2).
#[must_use]
pub fn two_pass_grey() -> PartialGrey {
    PartialGrey::parse(match option_env!("E1003_PARTIAL_GREY") {
        Some(v) => v,
        None => "2",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_line_matches_the_build_env() {
        assert_eq!(boot_line(), format!("partial path: {PARTIAL_PATH}"));
    }

    #[test]
    fn path_letter_matches_two_pass_flag() {
        assert_eq!(path_letter(), if is_two_pass() { 'B' } else { 'A' });
    }
}
