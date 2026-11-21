#!/usr/bin/env bash
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEV="$ROOT/scripts/device"
DATA="$ROOT/fw/tools/testdata"
fails=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

check() { # name status
  if [ "$2" -eq 0 ]; then echo "ok   $1"; else echo "FAIL $1"; fails=$((fails + 1)); fi
}
mode_of() { python3 -c 'import os, sys; print(oct(os.stat(sys.argv[1]).st_mode & 0o777))' "$1"; }

for name in boot-ok boot-reset-loop; do
  python3 "$DEV/parse-boot-log.py" "$DATA/$name.log" 2>&1 | diff - "$DATA/$name.md"
  check "parse-boot-log: $name table" $?
done
python3 "$DEV/parse-boot-log.py" >/dev/null 2>&1
[ $? -eq 2 ]
check "parse-boot-log: no argument exits 2" $?

mkdir -p "$tmp/bin" "$tmp/home"
: > "$tmp/home/export-esp.sh"
printf '#!/usr/bin/env bash\necho "cargo $*" >> "$FAKE_LOG"\n' > "$tmp/bin/cargo"
cat > "$tmp/bin/espflash" <<'FAKE'
#!/usr/bin/env bash
echo "espflash $*" >> "$FAKE_LOG"
for last; do :; done
case " $* " in
  *" --merge "*)
    python3 - "$last" "${FAKE_PTABLE_MAGIC:-aa50}" <<'PY'
import sys
table = bytes.fromhex(sys.argv[2]) + b"P" * (0x1000 - 2)
open(sys.argv[1], "wb").write(b"B" * 0x8000 + table + b"\xff" * 0x17000 + b"APP-IMAGE")
PY
    ;;
  *) printf 'APP-IMAGE' > "$last" ;;
esac
FAKE
chmod +x "$tmp/bin/cargo" "$tmp/bin/espflash"
art="$tmp/art"
FAKE_LOG="$tmp/build.log" HOME="$tmp/home" PATH="$tmp/bin:$PATH" \
  "$DEV/make-artifacts.sh" "$art" >"$tmp/art.out" 2>&1 || cat "$tmp/art.out"
check "make-artifacts: exit 0" $?
[ "$(wc -c < "$art/boot.bin")" -eq 32768 ] && ! LC_ALL=C grep -q '[^B]' "$art/boot.bin"
check "make-artifacts: boot.bin is the first 0x8000 bytes" $?
[ "$(wc -c < "$art/ptable.bin")" -eq 4096 ] && [ "$(head -c 2 "$art/ptable.bin" | od -An -tx1 | tr -d ' ')" = "aa50" ]
check "make-artifacts: ptable.bin is 0x8000-0x9000" $?
[ "$(cat "$art/app.bin")" = "APP-IMAGE" ] && (cd "$art" && sha256sum -c SHA256SUMS >/dev/null 2>&1) &&
  [ "$(wc -l < "$art/SHA256SUMS")" -eq 3 ]
check "make-artifacts: app.bin and SHA256SUMS" $?
grep -q '^cargo build --release --locked$' "$tmp/build.log" && grep -q -- '--merge' "$tmp/build.log"
check "make-artifacts: release build and save-image --merge" $?
FAKE_PTABLE_MAGIC=0000 FAKE_LOG="$tmp/build.log" HOME="$tmp/home" PATH="$tmp/bin:$PATH" \
  "$DEV/make-artifacts.sh" "$tmp/art-bad" >"$tmp/art-bad.out" 2>&1
[ $? -eq 1 ] && [ ! -e "$tmp/art-bad/SHA256SUMS" ] && grep -q "no partition table" "$tmp/art-bad.out"
check "make-artifacts: stops when 0x8000 has no partition table" $?

cat > "$tmp/bin/fake-esptool" <<'FAKE'
#!/usr/bin/env bash
echo "$*" >> "$FAKE_LOG"
while [ $# -gt 0 ]; do
  if [ "$1" = "--baud" ]; then
    case " ${FAKE_BAD_BAUDS:-} " in *" $2 "*) exit 1 ;; esac
  fi
  shift
done
FAKE
chmod +x "$tmp/bin/fake-esptool"
mkdir "$tmp/py"
cat > "$tmp/py/serial.py" <<'FAKE'
"""Fake pyserial. The port name is the path of a file with the serial data."""
import os


class SerialException(Exception):
    pass


class Serial:
    def __init__(self):
        self.port = None
        self.baudrate = None
        self.timeout = None
        self._data = b""

    def __setattr__(self, name, value):
        if name in ("dtr", "rts", "baudrate") and value is not None:
            with open(os.environ["FAKE_SERIAL_LOG"], "a") as f:
                f.write(f"{name}={value}\n")
        object.__setattr__(self, name, value)

    def open(self):
        with open(os.environ["FAKE_SERIAL_LOG"], "a") as f:
            f.write("open\n")
        with open(self.port, "rb") as f:
            self._data = f.read()

    @property
    def in_waiting(self):
        return min(len(self._data), 7)

    def read(self, size):
        chunk, self._data = self._data[:size], self._data[size:]
        return chunk

    def close(self):
        pass
FAKE
flash() { # args...
  rm -f "$tmp/esptool.log" "$tmp/serial.log"
  FAKE_LOG="$tmp/esptool.log" FAKE_SERIAL_LOG="$tmp/serial.log" PYTHONPATH="$tmp/py" \
    ESPTOOL="$tmp/bin/fake-esptool" "$DEV/flash-and-capture.sh" "$@" >"$tmp/flash.out" 2>&1
}
port="$tmp/port"
{
  cat "$DATA/boot-ok.log"
  echo "I (203900) e1003_fw: line after the deep sleep line"
} > "$port"
head -c 24576 /dev/zero > "$tmp/nvs.bin"

flash --dir "$art" --port "$port" --nvs "$tmp/nvs.bin" --log "$tmp/cap.log"
check "flash: full run exits 0" $?
want="--chip esp32s3 --port $port --baud 921600 --after no-reset erase-region 0xF000 0x2000
--chip esp32s3 --port $port --baud 921600 --after no-reset write-flash 0x0 $art/boot.bin 0x8000 $art/ptable.bin 0x9000 $tmp/nvs.bin 0x20000 $art/app.bin"
[ "$(cat "$tmp/esptool.log")" = "$want" ]
check "flash: erase otadata, then one write-flash with four images" $?
[ "$(tail -n 1 "$tmp/cap.log")" = "I (203500) e1003_fw: deep sleep for 1800 s or GPIO4" ]
check "capture: stops at the first deep sleep line" $?
[ "$(mode_of "$tmp/cap.log")" = "0o600" ]
check "capture: log file has mode 600" $?
[ "$(tr '\n' ' ' < "$tmp/serial.log")" = "baudrate=115200 dtr=False rts=False open rts=True rts=False " ]
check "capture: 115200, DTR and RTS low, one reset pulse" $?
grep -qF '| deep sleep | for 1800 s, log time 203500 ms |' "$tmp/flash.out"
check "flash: prints the timing table" $?

flash --dir "$art" --port "$port" --app-only --log "$tmp/cap.log"
rc=$?
[ "$rc" -eq 0 ] && [ "$(sed -n 2p "$tmp/esptool.log" | sed 's/.*write-flash //')" = "0x20000 $art/app.bin" ] &&
  [ "$(wc -l < "$tmp/esptool.log")" -eq 2 ]
check "flash: --app-only writes only the app" $?

FAKE_BAD_BAUDS="921600 460800" flash --dir "$art" --port "$port" --log "$tmp/cap.log"
rc=$?
[ "$rc" -eq 0 ] &&
  [ "$(sed -E 's/.*--baud ([0-9]+) .*no-reset ([a-z-]+).*/\1 \2/' "$tmp/esptool.log" | tr '\n' ',')" = \
    "921600 erase-region,460800 erase-region,230400 erase-region,230400 write-flash," ]
check "flash: baud falls back 921600, 460800, 230400" $?
FAKE_BAD_BAUDS="921600 460800 230400" flash --dir "$art" --port "$port" --log "$tmp/none.log"
[ $? -eq 1 ] && [ ! -e "$tmp/none.log" ]
check "flash: stops when all bauds fail" $?

cp -r "$art" "$tmp/bad"
printf 'X' >> "$tmp/bad/app.bin"
flash --dir "$tmp/bad" --port "$port" --log "$tmp/none.log"
[ $? -eq 1 ] && [ ! -e "$tmp/esptool.log" ] && grep -q 'sha256 mismatch for app.bin' "$tmp/flash.out"
check "flash: sha256 mismatch stops before any write" $?
cp -r "$art" "$tmp/nosum"
grep -v ptable "$art/SHA256SUMS" > "$tmp/nosum/SHA256SUMS"
flash --dir "$tmp/nosum" --port "$port" --log "$tmp/none.log"
[ $? -eq 1 ] && [ ! -e "$tmp/esptool.log" ]
check "flash: a file without a sha256 stops before any write" $?
printf 'short' > "$tmp/short-nvs.bin"
flash --dir "$art" --port "$port" --nvs "$tmp/short-nvs.bin" --log "$tmp/none.log"
[ $? -eq 1 ] && [ ! -e "$tmp/esptool.log" ]
check "flash: nvs.bin with a wrong size stops before any write" $?
flash --dir "$art"
[ $? -eq 2 ]
check "flash: missing port exits 2" $?
flash --dir "$art" --port "$port" --app-only --nvs "$tmp/nvs.bin"
[ $? -eq 2 ]
check "flash: --app-only with --nvs exits 2" $?

secret="invented-net-$$"
{
  echo "rst:0x1 (POWERON),boot:0x8 (SPI_FAST_FLASH_BOOT)"
  printf 'I (300) wifi: connected, SS%s %s\n' "ID" "$secret"
  echo "I (900) e1003_fw: deep sleep for 1800 s or GPIO4"
} > "$port"
flash --dir "$art" --port "$port" --app-only --log "$tmp/cap.log"
rc=$?
[ "$rc" -eq 0 ] && ! grep -q "$secret" "$tmp/cap.log" "$tmp/flash.out" && grep -q 'masked' "$tmp/cap.log"
check "capture: masks a line that has ssid (log file and output)" $?

cat "$DATA/boot-reset-loop.log" "$DATA/boot-ok.log" > "$port"
flash --dir "$art" --port "$port" --app-only --log "$tmp/cap.log"
rc=$?
[ "$rc" -eq 3 ] && grep -q 'capture stopped: panic' "$tmp/flash.out" && ! grep -q 'deep sleep for' "$tmp/cap.log" &&
  grep -qF '| panic or assert count |' "$tmp/flash.out"
check "capture: stops at a panic with exit 3 and prints the table" $?

{
  for _ in 1 2 3 4 5; do echo "rst:0x3 (RTC_SW_SYS_RST),boot:0x8 (SPI_FAST_FLASH_BOOT)"; done
  echo "I (900) e1003_fw: deep sleep for 1800 s or GPIO4"
} > "$port"
flash --dir "$art" --port "$port" --app-only --log "$tmp/cap.log"
rc=$?
[ "$rc" -eq 3 ] && grep -q 'capture stopped: reset loop' "$tmp/flash.out" && [ "$(wc -l < "$tmp/cap.log")" -eq 4 ]
check "capture: stops at a reset loop" $?

echo "I (300) e1003_fw: no sleep line" > "$port"
flash --dir "$art" --port "$port" --app-only --log "$tmp/cap.log" --timeout 1
rc=$?
[ "$rc" -eq 3 ] && grep -q 'capture stopped: timeout' "$tmp/flash.out"
check "capture: stops at the timeout" $?

mkdir "$tmp/py/esp_idf_nvs_partition_gen"
cat > "$tmp/py/esp_idf_nvs_partition_gen/__main__.py" <<'FAKE'
"""Fake NVS generator: copies the CSV for the test and writes an image of the given size."""
import os
import shutil
import sys

_, command, csv, out, size = sys.argv
shutil.copy(csv, os.environ["FAKE_NVS_CSV"])
print(open(csv).read())
with open(out, "wb") as f:
    f.write(b"\xff" * int(size, 0))
FAKE
values="$tmp/values.txt"
inv_net="invented-net-$$"
inv_pass="invented-pass-$$"
inv_url="http://invented-host-$$:8080"
write_values() { # file net pass url [bad_pass]
  python3 - "$@" <<'PY'
import sys

path, net, pw, url = sys.argv[1:5]
bad = sys.argv[5] if len(sys.argv) > 5 else None
k_net = "wifi_" + "ssid"
k_pw = "wifi_" + "pass"
lines = [
    "# comment=ignored",
    "ignored=x",
    f"{k_net}={net}",
    f"{k_pw}={bad or pw}",
    f"server_url={url}",
]
open(path, "w", encoding="utf-8").write("\n".join(lines) + "\n")
PY
}
write_values "$values" "$inv_net" "$inv_pass" "$inv_url"
nvs() { # args...
  FAKE_NVS_CSV="$tmp/nvs.csv" PYTHONPATH="$tmp/py" "$ROOT/fw/provision/make-nvs.sh" "$@" \
    >"$tmp/nvs.out" 2>"$tmp/nvs.err" < /dev/null
}
nvs --from-file "$values" --out "$tmp/made-nvs.bin"
check "make-nvs: --from-file exits 0" $?
[ "$(wc -c < "$tmp/made-nvs.bin")" -eq 24576 ] && [ "$(mode_of "$tmp/made-nvs.bin")" = "0o600" ]
check "make-nvs: image has 0x6000 bytes and mode 600" $?
! grep -q -e "$inv_net" -e "$inv_pass" -e "$inv_url" "$tmp/nvs.out" "$tmp/nvs.err"
check "make-nvs: prints no value (stdout and stderr)" $?
grep -qF "data,string,\"$inv_net\"" "$tmp/nvs.csv" && grep -qF "data,string,\"$inv_pass\"" "$tmp/nvs.csv" &&
  grep -qF "data,string,\"$inv_url\"" "$tmp/nvs.csv" && ! grep -q -e ota_ -e ask_ "$tmp/nvs.csv"
check "make-nvs: the image gets the values of the file" $?
inv_ask="invented-ask-token-$$"
ask_values() { # token silence
  cp "$values" "$tmp/ask-values.txt"
  printf 'ask_%s=%s\nask_silence_ms=%s\n' token "$1" "$2" >> "$tmp/ask-values.txt"
  nvs --from-file "$tmp/ask-values.txt" --out "$tmp/ask-nvs.bin"
}
ask_values "$inv_ask" 1200
[ $? -eq 0 ] && grep -qxF "ask_token,data,string,\"$inv_ask\"" "$tmp/nvs.csv" &&
  grep -qx "ask_silence_ms,data,u32,1200" "$tmp/nvs.csv" && ! grep -q "$inv_ask" "$tmp/nvs.out" "$tmp/nvs.err"
check "make-nvs: optional ask_token and ask_silence_ms, no value printed" $?
for bad in "two-words x 1200" "$inv_ask 2001" "$inv_ask 599" "$inv_ask 1e3"; do
  rm -f "$tmp/ask-nvs.bin"
  ask_values "${bad% *}" "${bad##* }"
  [ $? -eq 1 ] && [ ! -e "$tmp/ask-nvs.bin" ] && ! grep -q -e "$inv_ask" -e two-words "$tmp/nvs.out" "$tmp/nvs.err"
  check "make-nvs: a bad ask value (${bad##* }) stops with no value in the output" $?
done
write_values "$values" "$inv_net" "$inv_pass" "$inv_url" short
nvs --from-file "$values" --out "$tmp/bad-nvs.bin"
[ $? -eq 1 ] && [ ! -e "$tmp/bad-nvs.bin" ] && ! grep -q -e "$inv_net" -e short "$tmp/nvs.out" "$tmp/nvs.err"
check "make-nvs: a bad value stops with no value in the output" $?
nvs --from-file "$tmp/no-such-file" --out "$tmp/bad-nvs.bin"
[ $? -eq 1 ] && [ ! -e "$tmp/bad-nvs.bin" ]
check "make-nvs: a missing value file stops" $?

mic="$DATA/mic-test.log"
python3 "$DEV/mic-test-capture.py" --input "$mic" --out "$tmp/mic.wav" > "$tmp/mic.out" 2>&1
[ $? -eq 0 ] && [ "$(mode_of "$tmp/mic.wav")" = "0o600" ] && python3 - "$tmp/mic.wav" <<'PY'
import sys, wave
with wave.open(sys.argv[1]) as w:
    ok = (w.getnchannels(), w.getsampwidth(), w.getframerate()) == (1, 2, 16000)
    sys.exit(0 if ok and w.readframes(10).hex() == "0100feff341264009cff" else 1)
PY
check "mic-test-capture: frames give a 16 kHz 16-bit mono WAV with mode 600" $?
! grep -q -e 0100feff -e enable= -e rms= "$tmp/mic.out" && grep -q 'wrote 5 samples' "$tmp/mic.out"
check "mic-test-capture: output has counts only" $?
sed 's/ 01ff$/ 01fe/' "$mic" > "$tmp/mic-sum.log"
python3 "$DEV/mic-test-capture.py" --input "$tmp/mic-sum.log" --out "$tmp/mic-sum.wav" >/dev/null 2>&1
[ $? -eq 1 ] && [ ! -e "$tmp/mic-sum.wav" ]
check "mic-test-capture: a checksum error stops with no WAV" $?
grep -v '^MICPCM 0 ' "$mic" > "$tmp/mic-gap.log"
python3 "$DEV/mic-test-capture.py" --input "$tmp/mic-gap.log" --out "$tmp/mic-gap.wav" >/dev/null 2>&1
[ $? -eq 1 ] && [ ! -e "$tmp/mic-gap.wav" ]
check "mic-test-capture: a missing frame stops with no WAV" $?
grep -v '^MICPCM END' "$mic" > "$tmp/mic-cut.log"
python3 "$DEV/mic-test-capture.py" --input "$tmp/mic-cut.log" --out "$tmp/mic-cut.wav" >/dev/null 2>&1
[ $? -eq 3 ] && [ ! -e "$tmp/mic-cut.wav" ]
check "mic-test-capture: no END line exits 3 with no WAV" $?

cat > "$tmp/ask-client.py" <<'PY'
"""Starts the fake ask server on loopback, sends one chunked POST /ask, prints a summary."""
import http.client, json, subprocess, sys, time
server_py, cwd, *args = sys.argv[1:]
srv = subprocess.Popen([sys.executable, server_py, "--host", "127.0.0.1", "--port", "0",
                        "--once", *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd)
port = int(srv.stdout.readline().decode().split("port=")[1])
conn = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
conn.putrequest("POST", "/ask")
for k, v in (("X-Ask-Id", "0badc0de"), ("Authorization", "Bearer invented-token"),
             ("Transfer-Encoding", "chunked")):
    conn.putheader(k, v)
conn.endheaders()
body = b"Z" * 10000
for i in range(0, len(body), 4096):
    part = body[i:i + 4096]
    conn.send(b"%x\r\n%s\r\n" % (len(part), part))
conn.send(b"0\r\n\r\n")
start, out = time.monotonic(), []
resp = conn.getresponse()
out.append(f"status={resp.status}")
try:
    if resp.status != 200:
        out.append("body=" + resp.read().decode())
    for line in iter(resp.readline, b""):
        e = json.loads(line)
        out.append(f"event={e['event']} id={e['id']} t_ms={int((time.monotonic() - start) * 1000)}")
    out.append("end=ok" if resp.chunk_left is None else "end=cut")
except (http.client.IncompleteRead, ValueError):
    out.append("end=cut")
except TimeoutError:
    out.append("end=timeout")
srv.kill()
out += ["server: " + line for line in srv.communicate()[1].decode().splitlines()]
print("\n".join(out))
PY
ask_fix="$ROOT/crates/e1003-core/tests/fixtures/ask/valid"
mkdir -p "$tmp/ask-cwd"
ask() { # out args...
  local out=$1
  shift
  python3 "$tmp/ask-client.py" "$DEV/fake-ask-server.py" "$tmp/ask-cwd" "$@" > "$tmp/$out" 2>&1
}
t_ms() { sed -n "s/^event=$2 .* t_ms=\([0-9]*\)$/\1/p" "$tmp/$1"; }
ask ask-number --fixture "$ask_fix/number.ndjson"
[ "$(grep -c '^event=' "$tmp/ask-number")" -eq 2 ] &&
  grep -A1 '^event=transcript id=0badc0de ' "$tmp/ask-number" | grep -q '^event=answer id=0badc0de ' &&
  grep -q '^end=ok' "$tmp/ask-number" &&
  grep -q 'server: fake-ask ask id=0badc0de bytes=10000 chunks=3 bearer=1' "$tmp/ask-number"
check "fake-ask-server: fixture events in order with the request id, bytes counted" $?
! grep -q -e ZZZZ -e invented-token "$tmp/ask-number" && [ -z "$(ls -A "$tmp/ask-cwd")" ]
check "fake-ask-server: no audio and no token in the log, no file written" $?
ask ask-delay --fixture "$ask_fix/number.ndjson" --delay-ms 300
[ "$(t_ms ask-delay transcript)" -ge 250 ] && [ "$(t_ms ask-delay answer)" -ge 550 ]
check "fake-ask-server: --delay-ms waits before each event" $?
ask ask-delays --fixture "$ask_fix/number.ndjson" --delay-ms 0,400
[ "$(t_ms ask-delays transcript)" -lt 250 ] && [ "$(t_ms ask-delays answer)" -ge 350 ]
check "fake-ask-server: --delay-ms gives one delay per event" $?
ask ask-error --fixture "$ask_fix/no-speech.ndjson"
grep -q '^event=error id=0badc0de ' "$tmp/ask-error" && grep -q '^end=ok' "$tmp/ask-error"
check "fake-ask-server: an error event fixture" $?
ask ask-busy --fixture "$ask_fix/number.ndjson" --fail busy
grep -q '^status=503' "$tmp/ask-busy" &&
  grep -q '^body={"v": 1, "id": "0badc0de", "error": "busy"}' "$tmp/ask-busy"
check "fake-ask-server: --fail busy gives the status-code error" $?
ask ask-cut --fixture "$ask_fix/number.ndjson" --fail cut
[ "$(grep -c '^event=' "$tmp/ask-cut")" -eq 1 ] && grep -q '^end=cut' "$tmp/ask-cut"
check "fake-ask-server: --fail cut ends the stream after the transcript" $?
ask ask-stall --fixture "$ask_fix/number.ndjson" --fail stall
grep -q '^status=200' "$tmp/ask-stall" && ! grep -q '^event=' "$tmp/ask-stall" &&
  grep -q '^end=timeout' "$tmp/ask-stall"
check "fake-ask-server: --fail stall sends no event" $?
python3 "$DEV/fake-ask-server.py" --fixture "$tmp/no-such.ndjson" --port 0 >/dev/null 2>&1
[ $? -eq 2 ]
check "fake-ask-server: a missing fixture exits 2" $?

exit "$fails"
