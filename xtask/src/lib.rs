//! Host helper tasks. `xtask size --max 4MiB <file>` checks the firmware image size.
//! `xtask fonts` makes the glyph atlas (see [`fonts`]). `xtask icons` makes the child-safe mark
//! mask (see [`icons`]).

pub mod fonts;
pub mod icons;
pub mod release;

/// Parses a size such as `4096`, `512KiB` or `4MiB` to bytes.
#[must_use]
pub fn parse_size(text: &str) -> Option<u64> {
    let (num, mul) = if let Some(n) = text.strip_suffix("MiB") {
        (n, 1024 * 1024)
    } else if let Some(n) = text.strip_suffix("KiB") {
        (n, 1024)
    } else {
        (text, 1)
    };
    num.parse::<u64>().ok()?.checked_mul(mul)
}

/// Result of a size check.
#[derive(Debug, PartialEq, Eq)]
pub enum SizeCheck {
    /// The image fits.
    Ok,
    /// The image is too large by this many bytes.
    TooLarge(u64),
}

/// Compares an image size with the limit.
#[must_use]
pub fn check_size(actual: u64, max: u64) -> SizeCheck {
    if actual <= max {
        SizeCheck::Ok
    } else {
        SizeCheck::TooLarge(actual - max)
    }
}

/// Runs the command line. Returns the text to print or an error text.
///
/// # Errors
/// Returns an error text for bad arguments, a missing file or a too large image.
pub fn run(
    args: &[String],
    file_len: impl Fn(&str) -> std::io::Result<u64>,
) -> Result<String, String> {
    let [cmd, flag, max, file] = args else {
        return Err("usage: xtask size --max <SIZE> <FILE>".into());
    };
    if cmd != "size" || flag != "--max" {
        return Err("usage: xtask size --max <SIZE> <FILE>".into());
    }
    let max = parse_size(max).ok_or_else(|| format!("bad size: {max}"))?;
    let len = file_len(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    match check_size(len, max) {
        SizeCheck::Ok => Ok(format!("{file}: {len} bytes, limit {max}: OK")),
        SizeCheck::TooLarge(over) => Err(format!("{file}: {len} bytes, {over} bytes over {max}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn sizes_parse() {
        assert_eq!(parse_size("4096"), Some(4096));
        assert_eq!(parse_size("512KiB"), Some(512 * 1024));
        assert_eq!(parse_size("4MiB"), Some(4 * 1024 * 1024));
        assert_eq!(parse_size("4MB"), None);
        assert_eq!(parse_size("MiB"), None);
        assert_eq!(parse_size("99999999999999999MiB"), None);
    }

    #[test]
    fn size_check_compares() {
        assert_eq!(check_size(10, 10), SizeCheck::Ok);
        assert_eq!(check_size(11, 10), SizeCheck::TooLarge(1));
    }

    #[test]
    fn run_reports_ok_and_too_large() {
        let a = args(&["size", "--max", "1KiB", "fw.bin"]);
        assert!(run(&a, |_| Ok(1024)).is_ok());
        assert!(run(&a, |_| Ok(1025)).unwrap_err().contains("1 bytes over"));
    }

    #[test]
    fn run_rejects_bad_input() {
        assert!(run(&args(&["size"]), |_| Ok(0)).is_err());
        assert!(run(&args(&["big", "--max", "1", "f"]), |_| Ok(0)).is_err());
        assert!(run(&args(&["size", "--max", "x", "f"]), |_| Ok(0)).is_err());
        let missing = run(&args(&["size", "--max", "1", "f"]), |_| {
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        });
        assert!(missing.unwrap_err().contains("cannot read"));
    }
}
