#!/usr/bin/env python3
"""Prints the timing table of one boot log as Markdown (issue 133).

Usage: scripts/device/parse-boot-log.py <log file>
The table has: Wi-Fi, SNTP, fetch, each `refresh done`, each `update done in`, each LUT busy
phase, deep sleep, and the counts of panics or asserts, resets and `lut never busy` lines.
"""

import sys

import bootlog


def main(argv):
    if len(argv) != 2:
        print("usage: parse-boot-log.py <log file>", file=sys.stderr)
        return 2
    with open(argv[1], encoding="utf-8", errors="replace") as log:
        lines = log.read().splitlines()
    sys.stdout.write(bootlog.table(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
