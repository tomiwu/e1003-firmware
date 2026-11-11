//! Main task stack budget (issue 111). Pure, so the host can test it with `rustc --test`.
//!
//! The panel refresh keeps about 17 KiB of driver buffers on the main task stack: the 8 KiB
//! chunk, the 8 KiB bulk SPI buffer and one 936 B row. With the old 16 KiB stack, the main
//! task wrote below the end of its stack. FreeRTOS keeps the TCB above the stack, so the
//! overflow changed the memory of the block below it. That block was the esp_timer task TCB.
//! The next esp_timer ISR (the first Wi-Fi timer) then failed the assert in
//! `vTaskGenericNotifyGiveFromISR`. The 8 KiB SPI chunks (issue 127) need more headroom than
//! the old 32 KiB budget.

/// Main task stack in bytes. `sdkconfig.defaults` must set the same value.
pub const MAIN_STACK_BYTES: u32 = 49152;
/// Least free main stack in bytes that is not a warning.
pub const MIN_FREE_BYTES: u32 = 4096;
/// Image-load chunk size in bytes. Keep equal to `bsp::SPI_DMA_BYTES` and the driver chunk.
pub const SPI_CHUNK_BYTES: u32 = 8192;

/// Bytes for one full panel row at 4 bpp (PRD: 1872 wide).
const ROW_BYTES: u32 = 1872 / 2;

/// The main stack holds two refresh buffer sets (chunk + bulk SPI + one row) plus
/// [`MIN_FREE_BYTES`]. Checked at compile time so a larger DMA chunk cannot ship
/// with the old stack size.
const _: () = assert!(
    MAIN_STACK_BYTES >= 2 * (SPI_CHUNK_BYTES + SPI_CHUNK_BYTES + ROW_BYTES) + MIN_FREE_BYTES
);

/// The log line with the least free main stack since boot, after `phase`.
#[must_use]
pub fn headroom(phase: &str, free_bytes: u32) -> String {
    format!("stack main: {free_bytes} B free after {phase} (of {MAIN_STACK_BYTES} B)")
}

/// True when the free main stack is less than [`MIN_FREE_BYTES`].
#[must_use]
pub fn low(free_bytes: u32) -> bool {
    free_bytes < MIN_FREE_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: &str = include_str!("../sdkconfig.defaults");
    const SELF_CHECK: &str = include_str!("../sdkconfig.self-check");

    /// The value of `key` in sdkconfig text (`KEY=value` lines). `None` when the key is absent.
    fn sdkconfig_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
        text.lines()
            .filter_map(|line| line.trim().split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }

    #[test]
    fn headroom_line_has_phase_and_size() {
        assert_eq!(
            headroom("wifi start", 5120),
            "stack main: 5120 B free after wifi start (of 49152 B)"
        );
    }

    #[test]
    fn low_is_under_the_limit() {
        assert!(low(MIN_FREE_BYTES - 1));
        assert!(!low(MIN_FREE_BYTES));
    }

    #[test]
    fn sdkconfig_value_finds_the_key() {
        let text = "A=1\n# B=2\n  C=y\n";
        assert_eq!(sdkconfig_value(text, "A"), Some("1"));
        assert_eq!(sdkconfig_value(text, "C"), Some("y"));
        assert_eq!(sdkconfig_value(text, "B"), None);
        assert_eq!(sdkconfig_value(text, "D"), None);
    }

    #[test]
    fn defaults_set_the_main_stack_budget() {
        let value = sdkconfig_value(DEFAULTS, "CONFIG_ESP_MAIN_TASK_STACK_SIZE");
        assert_eq!(value, Some(MAIN_STACK_BYTES.to_string().as_str()));
    }

    #[test]
    fn main_stack_holds_the_refresh_buffers_with_headroom() {
        let floor = 2 * (SPI_CHUNK_BYTES + SPI_CHUNK_BYTES + ROW_BYTES) + MIN_FREE_BYTES;
        assert!(MAIN_STACK_BYTES >= floor);
        assert_eq!(SPI_CHUNK_BYTES, 8192);
    }

    #[test]
    fn self_check_turns_on_the_memory_checks() {
        for key in [
            "CONFIG_FREERTOS_CHECK_STACKOVERFLOW_CANARY",
            "CONFIG_FREERTOS_WATCHPOINT_END_OF_STACK",
            "CONFIG_HEAP_POISONING_COMPREHENSIVE",
            "CONFIG_COMPILER_STACK_CHECK_MODE_STRONG",
        ] {
            assert_eq!(sdkconfig_value(SELF_CHECK, key), Some("y"), "{key}");
        }
    }
}
