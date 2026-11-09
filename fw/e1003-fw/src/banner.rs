//! Boot banner text. Pure std code with no ESP-IDF dependency, so the host can test it
//! with `rustc --test` (see `scripts/test-fw-host.sh`).

/// Makes the one line that the firmware logs at boot. It contains no personal data.
#[must_use]
pub fn boot_line(version: &str, width: u16, height: u16) -> String {
    format!("e1003-fw {version} boot, panel {width}x{height}")
}

#[cfg(test)]
mod tests {
    use super::boot_line;

    #[test]
    fn boot_line_has_version_and_panel_size() {
        assert_eq!(
            boot_line("0.1.0", 1872, 1404),
            "e1003-fw 0.1.0 boot, panel 1872x1404"
        );
    }
}
