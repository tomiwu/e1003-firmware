#!/usr/bin/env python3
"""Captures the serial log of the device until the first `deep sleep for` line (issue 133).

Usage: scripts/device/capture-serial.py --port PORT --log FILE [--timeout S] [--reset]
The port opens at 115200 baud with DTR and RTS low. `--reset` makes one RTS pulse (EN low)
after the port is open, so the capture starts at the first boot line.
The capture also stops at a panic, at a reset loop or at the timeout.
The log file has mode 600. A line that has `ssid` is masked in the file and in the output.
Exit codes: 0 deep sleep, 3 panic, reset loop or timeout.
Needs: python3 with pyserial.
"""

import argparse
import os
import sys
import time

import bootlog

BAUD = 115200
RESET_PULSE_S = 0.2
RETRY_S = 0.5


def open_port(port):
    """Open the port with DTR and RTS low. The lines are set before the open."""
    import serial

    ser = serial.Serial()
    ser.port = port
    ser.baudrate = BAUD
    ser.timeout = 1
    ser.dtr = False
    ser.rts = False
    ser.open()
    return ser


def pulse_reset(ser):
    """Reset the device: RTS high pulls EN low. RTS is low again after the pulse."""
    ser.rts = True
    time.sleep(RESET_PULSE_S)
    ser.rts = False


class LineReader:
    """Reads full lines from the port. Opens the port again when the USB device goes away."""

    def __init__(self, port, ser):
        self.port = port
        self.ser = ser
        self.buffer = b""

    def read_bytes(self):
        """Read the bytes that are ready. Return no bytes after a port error."""
        try:
            if self.ser is None:
                self.ser = open_port(self.port)
            return self.ser.read(max(1, self.ser.in_waiting))
        except OSError:
            # pyserial errors are OSError. A reset can remove a native USB port for a moment.
            self.ser = None
            time.sleep(RETRY_S)
            return b""

    def read_line(self):
        """Return one line of text, or None when no full line is ready."""
        if b"\n" not in self.buffer:
            self.buffer += self.read_bytes()
        if b"\n" not in self.buffer:
            return None
        line, self.buffer = self.buffer.split(b"\n", 1)
        return line.decode("utf-8", errors="replace").rstrip("\r")


def open_log(path):
    """Open the log file for writing with mode 600."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)
    return os.fdopen(fd, "w", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description="Capture the serial log until deep sleep.")
    parser.add_argument("--port", required=True)
    parser.add_argument("--log", required=True)
    parser.add_argument("--timeout", type=float, default=240.0)
    parser.add_argument("--reset", action="store_true")
    args = parser.parse_args()

    ser = open_port(args.port)
    if args.reset:
        pulse_reset(ser)
    reader = LineReader(args.port, ser)
    with open_log(args.log) as log:

        def write(line):
            log.write(line + "\n")
            log.flush()
            print(line, flush=True)

        reason = bootlog.capture(reader.read_line, write, time.monotonic, args.timeout)
    print(f"capture stopped: {reason}")
    return 0 if reason == "deep sleep" else 3


if __name__ == "__main__":
    sys.exit(main())
