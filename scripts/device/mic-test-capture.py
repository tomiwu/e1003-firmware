#!/usr/bin/env python3
"""Reads the PCM frame lines of the `mic-test` build (#293) and writes a WAV file.

Usage: scripts/device/mic-test-capture.py (--port PORT | --input LOG) --out FILE [--timeout S]
The firmware prints the frames only when it was built with E1003_MIC_DUMP=1.
Frame lines (format: fw/e1003-fw/src/mic_level.rs):
  MICPCM BEGIN rate=16000 bits=16 channels=1 samples=<n>
  MICPCM <seq> <bytes> <hex> <sum>   (sum: 16-bit sum of the payload bytes, 4 hex digits)
  MICPCM END frames=<n> samples=<n>
Other lines are ignored. The WAV file (16 kHz, 16-bit, mono) has mode 600 and stays on this
computer. The output has counts only: no samples and no log text.
Exit codes: 0 WAV written, 1 bad frame, 3 no END line before the timeout or the end of LOG.
Needs: python3; pyserial only with --port.
"""

import argparse
import os
import sys
import time
import wave

TAG = "MICPCM"
RATE = 16000
BAUD = 115200


class FrameError(Exception):
    """A frame line is wrong or out of order."""


def decode(fields):
    """Return (seq, payload) of the fields of one frame line."""
    if len(fields) != 5:
        raise FrameError(f"frame line has {len(fields)} fields")
    try:
        seq, size, total = int(fields[1]), int(fields[2]), int(fields[4], 16)
        payload = bytes.fromhex(fields[3])
    except ValueError as err:
        raise FrameError("frame field is not a number") from err
    if len(payload) != size or size % 2:
        raise FrameError(f"frame {seq}: wrong byte count")
    if sum(payload) & 0xFFFF != total:
        raise FrameError(f"frame {seq}: checksum")
    return seq, payload


def collect(lines):
    """Return the PCM bytes from BEGIN to END, or None when no END line comes."""
    pcm, count = None, 0
    for line in lines:
        start = line.find(TAG + " ")
        if start < 0:
            continue
        fields = line[start:].split()
        kind = fields[1] if len(fields) > 1 else ""
        if kind == "BEGIN":
            if f"rate={RATE}" not in fields or "bits=16" not in fields or "channels=1" not in fields:
                raise FrameError("BEGIN line is not 16 kHz, 16-bit, mono")
            pcm, count = bytearray(), 0
        elif pcm is None:
            raise FrameError("frame line before BEGIN")
        elif kind == "END":
            if fields[2:] != [f"frames={count}", f"samples={len(pcm) // 2}"]:
                raise FrameError("END line does not match the frames")
            return bytes(pcm)
        else:
            seq, payload = decode(fields)
            if seq != count:
                raise FrameError(f"frame {seq}: expected frame {count}")
            pcm += payload
            count += 1
    return None


def port_lines(port, timeout):
    """Yield the text lines of the port until the timeout. DTR and RTS stay low (no reset)."""
    import serial

    ser = serial.Serial()
    ser.port, ser.baudrate, ser.timeout = port, BAUD, 1
    ser.dtr = False
    ser.rts = False
    ser.open()
    deadline = time.monotonic() + timeout
    buffer = b""
    while time.monotonic() < deadline:
        buffer += ser.read(max(1, ser.in_waiting))
        while b"\n" in buffer:
            line, buffer = buffer.split(b"\n", 1)
            yield line.decode("utf-8", errors="replace").rstrip("\r")


def write_wav(path, pcm):
    """Write 16 kHz, 16-bit, mono PCM to a WAV file with mode 600."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)
    with os.fdopen(fd, "wb") as out, wave.open(out, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(RATE)
        wav.writeframes(pcm)


def main():
    parser = argparse.ArgumentParser(description="Write the mic-test PCM frames to a WAV file.")
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--port")
    source.add_argument("--input")
    parser.add_argument("--out", required=True)
    parser.add_argument("--timeout", type=float, default=120.0)
    args = parser.parse_args()
    try:
        if args.input:
            with open(args.input, encoding="utf-8", errors="replace") as log:
                pcm = collect(log)
        else:
            pcm = collect(port_lines(args.port, args.timeout))
    except FrameError as err:
        print(f"mic-test-capture: {err}", file=sys.stderr)
        return 1
    if pcm is None:
        print("mic-test-capture: no END line", file=sys.stderr)
        return 3
    write_wav(args.out, pcm)
    print(f"mic-test-capture: wrote {len(pcm) // 2} samples ({len(pcm) // 2 / RATE:.2f} s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
