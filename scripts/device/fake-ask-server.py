#!/usr/bin/env python3
"""Fake ask server for device tests (PRD voice-ask section 15 item 7). Standard library only.

Answers POST /ask with the NDJSON events of a fixture file (ask contract v1). The id of each
event is the X-Ask-Id of the request. It reads the audio body, counts the bytes and keeps no
audio. The log has the id, the byte count and the times only.

  fake-ask-server.py --fixture crates/e1003-core/tests/fixtures/ask/valid/number.ndjson
  options: --port 8787 --delay-ms 300,1500 (before each event; the last value repeats)
           --fail busy|unauthorized|bad_audio|too_long (status-code error) | cut (stream cut
           after the first event) | stall (no event, then close)  --once (one request, exit)
"""
import argparse
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

STATUS = {"bad_audio": 400, "unauthorized": 401, "too_long": 413, "busy": 503}
STALL_S = 30


def log(text):
    print(f"fake-ask {text}", file=sys.stderr, flush=True)


def read_body(rfile, headers):
    """Reads the body and drops it. Returns (bytes, chunks)."""
    if "chunked" not in headers.get("Transfer-Encoding", ""):
        size = int(headers.get("Content-Length") or 0)
        return len(rfile.read(size)), 1
    total = chunks = 0
    while True:
        size = int(rfile.readline().split(b";")[0].strip() or b"0", 16)
        if size == 0:
            while rfile.readline() not in (b"\r\n", b"\n", b""):
                pass
            return total, chunks
        left = size
        while left:
            got = len(rfile.read(min(left, 65536)))
            if not got:
                raise ConnectionError("body cut")
            left -= got
        rfile.readline()
        total, chunks = total + size, chunks + 1


def events(path, ask_id):
    lines = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.strip():
                event = json.loads(line)
                event.pop("_note", None)
                event["id"] = ask_id
                lines.append(json.dumps(event, ensure_ascii=False, separators=(",", ":")))
    return lines


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def chunk(self, data):
        self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
        self.wfile.flush()

    def do_POST(self):
        cfg, start = self.server.cfg, time.monotonic()
        ask_id = self.headers.get("X-Ask-Id", "")
        size, chunks = read_body(self.rfile, self.headers)
        bearer = self.headers.get("Authorization", "").startswith("Bearer ")
        log(f"ask id={ask_id} bytes={size} chunks={chunks} bearer={int(bearer)}")
        if self.path != "/ask" or cfg.fail in STATUS:
            code = "not_found" if self.path != "/ask" else cfg.fail
            body = json.dumps({"v": 1, "id": ask_id, "error": code}).encode()
            self.send_response(STATUS.get(code, 404))
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson")
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        self.wfile.flush()
        lines = [] if cfg.fail == "stall" else events(cfg.fixture, ask_id)
        for n, line in enumerate(lines):
            time.sleep(cfg.delays[min(n, len(cfg.delays) - 1)] / 1000)
            if cfg.fail == "cut" and n == 1:
                break
            self.chunk(line.encode() + b"\n")
            log(f"event {n + 1} t_ms={int((time.monotonic() - start) * 1000)}")
        if cfg.fail in ("cut", "stall"):
            time.sleep(STALL_S if cfg.fail == "stall" else 0)
            self.close_connection = True
            return
        self.wfile.write(b"0\r\n\r\n")


def main():
    p = argparse.ArgumentParser(description="Fake ask server (POST /ask) for device tests.")
    p.add_argument("--fixture", required=True)
    p.add_argument("--host", default="0.0.0.0")
    p.add_argument("--port", type=int, default=8787)
    p.add_argument("--delay-ms", default="0")
    p.add_argument("--fail", choices=sorted(STATUS) + ["cut", "stall"])
    p.add_argument("--once", action="store_true")
    cfg = p.parse_args()
    try:
        cfg.delays = [int(ms) for ms in cfg.delay_ms.split(",")]
        events(cfg.fixture, "00000000")
    except (OSError, ValueError) as e:
        p.error(f"bad fixture or delay: {e}")
    server = HTTPServer((cfg.host, cfg.port), Handler)
    server.cfg = cfg
    print(f"fake-ask-server port={server.server_address[1]}", flush=True)
    if cfg.once:
        server.handle_request()
    else:
        server.serve_forever()


if __name__ == "__main__":
    main()
