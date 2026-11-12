"""Boot log rules for the device loop (issue 133).

The parser (parse-boot-log.py) and the serial capture (capture-serial.py) use this module.
The firmware makes the lines in fw/e1003-fw/src/boot_log.rs and fw/e1003-fw/src/sleep.rs.
The module uses the Python standard library only.
"""

import re

DEEP_SLEEP = re.compile(r"deep sleep for (\d+) s")
PANIC = re.compile(r"Guru Meditation Error|assert failed|abort\(\) was called")
RESET = re.compile(r"\brst:0x[0-9a-fA-F]+")
NEVER_BUSY = re.compile(r"lut never busy")
BOOT_TIMING = re.compile(r"boot timing (.*)")
BATTERY = re.compile(r"battery: pin (\d+) mV, bat (\d+) mV, (?:(\d+) %|unknown)")
BATTERY_SHORT_UNKNOWN = re.compile(r"battery: unknown$")
REFRESH_DONE = re.compile(r"boot\s+(\d+) ms: refresh done")
UPDATE_DONE = re.compile(r"update done in (\d+) ms (spi=\d+ Hz)")
LUT_BUSY = re.compile(r"it8951 lut busy (from \d+ ms to \d+ ms)")
LOG_TIME = re.compile(r"^\w \((\d+)\)")

MASKED_LINE = "[masked: a line with ssid]"
# A capture stops at this number of resets. The first reset is the start of the capture.
RESET_LOOP_COUNT = 4
# After a panic the capture keeps the lines up to the next reset, for at most this time.
PANIC_GRACE_S = 3.0


def mask(line):
    """Replace a line that can hold a Wi-Fi value."""
    return MASKED_LINE if "ssid" in line.lower() else line


def phase_ms(timing, name):
    """The time of one phase of the last `boot timing` line. `-` is a phase that did not run."""
    found = re.search(rf"\b{name}=(\d+)ms", timing or "")
    return f"{found.group(1)} ms" if found else "-"


def numbered(label, values):
    """One table row for each value. One row with `-` when there is no value."""
    if not values:
        return [(label, "-")]
    return [(f"{label} {i}", value) for i, value in enumerate(values, start=1)]


def battery_value(lines):
    """The last battery line: pin mV, cell mV and percent or unknown."""
    for line in reversed(lines):
        found = BATTERY.search(line)
        if found:
            pin_mv, bat_mv, percent = found.group(1), found.group(2), found.group(3)
            if percent:
                return f"pin {pin_mv} mV, bat {bat_mv} mV, {percent} %"
            return f"pin {pin_mv} mV, bat {bat_mv} mV, unknown"
        if BATTERY_SHORT_UNKNOWN.search(line.strip()):
            return "unknown"
    return "-"


def deep_sleep_value(lines):
    """The first deep sleep line: the sleep time and the log time of the line."""
    for line in lines:
        found = DEEP_SLEEP.search(line)
        if found:
            at = LOG_TIME.search(line)
            log_time = f", log time {at.group(1)} ms" if at else ""
            return f"for {found.group(1)} s{log_time}"
    return "-"


def all_matches(pattern, lines):
    """The matches of a pattern, one for each line that has it."""
    return [found for found in map(pattern.search, lines) if found]


def count(pattern, lines):
    """The number of lines that have a pattern, as text."""
    return str(len(all_matches(pattern, lines)))


def rows(lines):
    """The rows of the timing table as (item, value) pairs."""
    timings = all_matches(BOOT_TIMING, lines)
    timing = timings[-1].group(1) if timings else None
    refresh_done = all_matches(REFRESH_DONE, lines)
    update_done = all_matches(UPDATE_DONE, lines)
    lut_busy = all_matches(LUT_BUSY, lines)
    return [
        ("battery", battery_value(lines)),
        ("Wi-Fi", phase_ms(timing, "wifi")),
        ("SNTP", phase_ms(timing, "sntp")),
        ("fetch", phase_ms(timing, "fetch")),
        *numbered("refresh done", [f"{m.group(1)} ms" for m in refresh_done]),
        *numbered(
            "update done in",
            [f"{m.group(1)} ms, {m.group(2)}" for m in update_done],
        ),
        *numbered("LUT busy", [m.group(1) for m in lut_busy]),
        ("deep sleep", deep_sleep_value(lines)),
        ("panic or assert count", count(PANIC, lines)),
        ("reset count", count(RESET, lines)),
        ("lut never busy count", count(NEVER_BUSY, lines)),
    ]


def table(lines):
    """The timing table as Markdown text."""
    out = ["| Item | Value |", "|---|---|"]
    out += [f"| {item} | {value} |" for item, value in rows(lines)]
    return "\n".join(out) + "\n"


class Watch:
    """Finds the line that stops a capture."""

    def __init__(self):
        self.resets = 0
        self.panic = False

    def feed(self, line):
        """Return the stop reason for this line: a text, or None to continue."""
        if DEEP_SLEEP.search(line):
            return "deep sleep"
        if PANIC.search(line):
            self.panic = True
        if RESET.search(line):
            self.resets += 1
            if self.panic:
                return "panic"
            if self.resets >= RESET_LOOP_COUNT:
                return "reset loop"
        return None


def capture(read_line, write, now, timeout_s):
    """Copy masked lines from `read_line` to `write` until a stop line or the timeout.

    `read_line` returns one line of text, or None when no full line is ready.
    Returns the stop reason: `deep sleep`, `panic`, `reset loop` or `timeout`.
    """
    watch = Watch()
    deadline = now() + timeout_s
    grace_set = False
    while now() < deadline:
        line = read_line()
        if line is None:
            continue
        write(mask(line))
        reason = watch.feed(line)
        if reason:
            return reason
        if watch.panic and not grace_set:
            grace_set = True
            deadline = min(deadline, now() + PANIC_GRACE_S)
    return "panic" if watch.panic else "timeout"
