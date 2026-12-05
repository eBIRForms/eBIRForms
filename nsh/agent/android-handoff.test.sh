#!/usr/bin/env bash
# Tests android-handoff.sh against a stand-in adb (no device needed): `bash nsh/agent/android-handoff.test.sh`.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd -P)"
handoff="$here/android-handoff.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
failed=0

cat >"$work/token-order.py" <<'PYHELPER'
import sys
stop = token = start = None
for number, line in enumerate(open(sys.argv[1]), 1):
    if "am force-stop" in line and stop is None:
        stop = number
    if "files/gpui-agent-token" in line and stop is not None and number > stop and token is None:
        token = number
    if "am start" in line and start is None:
        start = number
raise SystemExit(0 if stop and token and start and stop < token < start else 1)
PYHELPER

check() { # name, then a command that must succeed
    local name="$1"
    shift
    if "$@"; then echo "ok   $name"; else
        echo "FAIL $name"
        failed=1
    fi
}

# A launcher is a live process that ends when the test says so: a until-loop, never a bare sleep.
hold_open() {
    while :; do sleep 1; done
}

# A stand-in SDK: its adb logs every call, lists $FAKE_DEVICES, and has the host installed once $work/installed exists.
sdk="$work/sdk"
mkdir -p "$sdk/platform-tools"
cat >"$sdk/platform-tools/adb" <<'ADB'
#!/usr/bin/env bash
echo "$*" >>"$FAKE_LOG"
[ -z "${FAKE_ADB_DELAY:-}" ] || sleep "$FAKE_ADB_DELAY"
case "$1" in
version) exit 0 ;;
devices)
    printf 'List of devices attached\n%b' "${FAKE_DEVICES:-}"
    exit 0
    ;;
esac
[ "$1" = -s ] || exit 64
case "$*" in
*"run-as com.longbridge.nsh.host true") [ -e "$FAKE_STATE/installed" ] ;;
*"shell -T"*) cat >"$FAKE_STATE/token-on-$2" ;;
esac
ADB
chmod +x "$sdk/platform-tools/adb"
export FAKE_LOG="$work/log" FAKE_STATE="$work"
two='emulator-5554\toffline\nR58M123\tdevice\nemulator-5556\tdevice\n'
run() { env -u ANDROID_HOME -u ANDROID_SDK_ROOT -u ANDROID_SERIAL -u LOCALAPPDATA "$@"; }

out="$(run ANDROID_HOME="$sdk" FAKE_DEVICES="$two" "$handoff" device)"
check "the device is the first one ready, as nsh picks it" [ "$out" = "$sdk/platform-tools/adb"$'\n'"R58M123" ]

out="$(run ANDROID_SDK_ROOT="$sdk" FAKE_DEVICES="$two" ANDROID_SERIAL=R58M123 "$handoff" device)"
check "ANDROID_SDK_ROOT and a matching ANDROID_SERIAL are accepted" [ "${out##*$'\n'}" = R58M123 ]

err="$(run ANDROID_HOME="$sdk" FAKE_DEVICES="$two" ANDROID_SERIAL=emulator-5556 "$handoff" device 2>&1)"
check "an ANDROID_SERIAL nsh would not launch on is refused" [ $? -ne 0 ]
check "the refusal names both devices" grep -q "emulator-5556.*R58M123" <<<"$err"

run ANDROID_HOME="$sdk" FAKE_DEVICES='emulator-5554\tunauthorized\n' "$handoff" device >/dev/null 2>&1
check "no ready device is refused" [ $? -ne 0 ]

home="$work/home"
mkdir -p "$home/Library/Android" && cp -R "$sdk" "$home/Library/Android/sdk"
out="$(run HOME="$home" FAKE_DEVICES="$two" "$handoff" device)"
check "macOS: Android Studio's default SDK is found" [ "${out%%$'\n'*}" = "$home/Library/Android/sdk/platform-tools/adb" ]

local_app="$work/AppData/Local"
mkdir -p "$local_app/Android" && cp -R "$sdk" "$local_app/Android/Sdk"
mv "$local_app/Android/Sdk/platform-tools/adb" "$local_app/Android/Sdk/platform-tools/adb.exe"
out="$(run HOME="$work/nowhere" LOCALAPPDATA="$local_app" FAKE_DEVICES="$two" "$handoff" device)"
check "Windows: %LOCALAPPDATA%\\Android\\Sdk and adb.exe are found" [ "${out%%$'\n'*}" = "$local_app/Android/Sdk/platform-tools/adb.exe" ]

err="$(run HOME="$work/nowhere" "$handoff" device 2>&1)"
check "no SDK is refused before anything is launched" [ $? -ne 0 ]
check "and says where it looked" grep -q "Android SDK not found" <<<"$err"

cp "$sdk/platform-tools/adb" "$work/adb.keep"
printf '#!/bin/sh\nexit 1\n' >"$sdk/platform-tools/adb"
run ANDROID_HOME="$sdk" FAKE_DEVICES="$two" "$handoff" device >/dev/null 2>&1
check "an adb that does not run is refused" [ $? -ne 0 ]
cp "$work/adb.keep" "$sdk/platform-tools/adb"

# The token: only to the chosen device, once the host is installed, and only while the launcher lives.
adb="$sdk/platform-tools/adb"
export GPUI_AGENT_TOKEN=handoff-test-token NSH_AGENT_TOKEN_PAUSE=0.05 NSH_AGENT_WINDOW_RESTART_PAUSE=0.01
: >"$FAKE_LOG"
hold_open &
launcher=$!
(while [ ! -s "$FAKE_LOG" ]; do sleep 0.05; done; : >"$work/installed") &
"$handoff" token "$adb" R58M123 "$launcher"
check "the token is stored once the host is installed" [ $? -eq 0 ]
check "it is the token, on the chosen device" [ "$(cat "$work/token-on-R58M123" 2>/dev/null)" = handoff-test-token ]
check "every adb call names the serial" [ -z "$(grep -v '^-s R58M123 ' "$FAKE_LOG")" ]
check "the token is in no adb argument" [ -z "$(grep handoff-test-token "$FAKE_LOG")" ]

# A launch that fails or is cancelled: the writer stops without writing, though the host is installed.
kill "$launcher" && wait "$launcher" 2>/dev/null
rm -f "$work/token-on-R58M123"
: >"$FAKE_LOG"
started=$SECONDS
"$handoff" token "$adb" R58M123 "$launcher"
check "a writer whose launcher is gone ends quietly" [ $? -eq 0 ]
check "and at once" [ $((SECONDS - started)) -lt 5 ]
check "nothing is written after a cancelled launch" [ ! -e "$work/token-on-R58M123" ]
check "nor is the device asked anything" [ ! -s "$FAKE_LOG" ]

# The launcher dies while the writer waits for the host.
rm -f "$work/installed"
hold_open &
launcher=$!
(while [ ! -s "$FAKE_LOG" ]; do sleep 0.05; done; kill "$launcher") &
started=$SECONDS
"$handoff" token "$adb" R58M123 "$launcher"
check "a launcher that dies mid-wait ends the writer" [ $? -eq 0 ] && [ $((SECONDS - started)) -lt 5 ]
check "with no token written" [ ! -e "$work/token-on-R58M123" ]

# A host that never installs is reported.
hold_open &
launcher=$!
err="$(NSH_AGENT_TOKEN_TRIES=3 "$handoff" token "$adb" R58M123 "$launcher" 2>&1)"
check "a host that never installs is reported" [ $? -ne 0 ]
check "by name" grep -q "was not stored on R58M123" <<<"$err"
kill "$launcher" 2>/dev/null

# plug mode, against a fake adb whose process table is the file $work/curpid: the test writes the pid the
# host runs under, the fake empties it on force-stop and fills it from $work/nextpid on a successful am start,
# so a process restart mid-watch is written exactly the way the real one is.
plugsdk="$work/plugsdk"
mkdir -p "$plugsdk"
cat >"$plugsdk/adb" <<'ADB'
#!/usr/bin/env bash
echo "$*" >>"$FAKE_LOG"
[ -z "${FAKE_ADB_DELAY:-}" ] || sleep "$FAKE_ADB_DELAY"
[ "$1" = -s ] || exit 64
shift 2
case "$*" in
"get-state") [ -e "$FAKE_STATE/device-gone" ] && exit 1; echo device ;;
"shell run-as com.longbridge.nsh.host true") [ -e "$FAKE_STATE/installed" ] ;;
"shell run-as com.longbridge.nsh.host mkdir -p "*) touch "$FAKE_STATE/device-dir-made" ;;
"shell run-as com.longbridge.nsh.host test -d "*) [ -e "$FAKE_STATE/device-dir-made" ] ;;
"shell pidof com.longbridge.nsh.host")
    echo x >>"$FAKE_STATE/pidof-calls"
    pid="$(cat "$FAKE_STATE/curpid" 2>/dev/null)"
    [ -n "$pid" ] || exit 1
    echo "$pid"
    ;;
"shell -T"*)
    cat >>"$FAKE_STATE/writes"
    case "$*" in
        *dev.env*) touch "$FAKE_STATE/dev-env-written" ;;
        *test-data/e2e-run/agent-token*) touch "$FAKE_STATE/device-agent-token" ;;
        *gpui-agent-token*) touch "$FAKE_STATE/window-agent-token" ;;
    esac
    ;;
"forward --remove "*) exit 0 ;;
"forward "*) exit 0 ;;
"shell am force-stop "*) : >"$FAKE_STATE/curpid" ; exit 0 ;;
"shell am start "*)
    touch "$FAKE_STATE/am-started"
    [ -e "$FAKE_STATE/nextpid" ] && cp "$FAKE_STATE/nextpid" "$FAKE_STATE/curpid"
    exit 0
    ;;
esac
ADB
chmod +x "$plugsdk/adb"
printf '' >"$work/writes"

# wait_for FILE [SECONDS]: poll until the file exists.
wait_for() {
    local end=$((SECONDS + ${2:-20}))
    while [ ! -e "$1" ]; do
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 0.05
    done
}

# simulate_launch PID: nsh's launch keeps answering pidof until the relaunch is on record. A one-shot write
# races the watcher's first force-stop, which erases it whenever the machine spawns the watcher slowly; the
# rewrite is what a real process does — it is there again after the stop, because nsh started it after.
simulate_launch() {
    (
        end=$((SECONDS + 40))
        while [ ! -e "$work/am-started" ] && [ "$SECONDS" -lt "$end" ]; do
            printf '%s\n' "$1" >"$work/curpid"
            sleep 0.05
        done
    ) &
}

# end_watcher PID: the launcher dies; the watcher must end on its own within a few seconds.
end_watcher() {
    kill "$1" 2>/dev/null
    wait "$1" 2>/dev/null
}

# A stale host that `nsh run` force-stops and replaces: the relaunch fires on the pid change, once, and every
# later process — the room transition restarts it during the sign-in recipe — gets a fresh token of its own.
touch "$work/installed"
printf '111\n' >"$work/curpid"
printf '222\n' >"$work/nextpid"
hold_open &
launcher=$!
GPUI_AGENT_TOKEN=t "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347 &
watcher=$!
# nsh's own launch appears once the stale host is stopped.
simulate_launch 222
check "a new pid relaunches the activity" wait_for "$work/am-started"
check "with the agent extras and the dev port" grep -q "am start -n com.longbridge.nsh.host/com.longbridge.nsh.DevActivity --es url ws://127.0.0.1:8347/ws --es GPUI_AGENT 1 --es GPUI_AGENT_ADDR 127.0.0.1:17421" "$FAKE_LOG"
check "and the window token was stored" [ -s "$work/writes" ]
# The relaunched process is 222; once its one write is in, a restart to 333 must bring a second fresh token.
# wait_for_write_count MIN PATTERN: poll until the fake adb's log holds at least MIN matching lines. The
# relaunch itself writes the static token, so no row may expect an absolute total: counts are relative to
# what the log held when the row began.
wait_for_write_count() {
    local end=$((SECONDS + 20)) n
    while true; do
        n="$(grep -c "$2" "$FAKE_LOG" 2>/dev/null)"
        [ "$n" -ge "$1" ] && return 0
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 0.05
    done
}

# wait_for_lines FILE MIN: poll until the file holds at least MIN lines.
wait_for_lines() {
    local end=$((SECONDS + 20)) n
    while true; do
        n="$(wc -l <"$1" 2>/dev/null || echo 0)"
        [ "$n" -ge "$2" ] && return 0
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 0.05
    done
}
check "the first new process gets one fresh token" wait_for_write_count 1 "dev.goldcoders.bir/agent-token"
writes_before="$(grep -c "dev.goldcoders.bir/agent-token" "$FAKE_LOG")"
printf '333\n' >"$work/curpid"
check "a second new pid gets a second fresh token" wait_for_write_count $((writes_before + 1)) "dev.goldcoders.bir/agent-token"
writes_after="$(grep -c "dev.goldcoders.bir/agent-token" "$FAKE_LOG")"
loops_before="$(wc -l <"$work/pidof-calls" 2>/dev/null || echo 0)"
check "the watcher keeps polling with the pid unchanged" wait_for_lines "$work/pidof-calls" $((loops_before + 4))
check "and no third write happens while the pid stays" bash -c '[ "$(grep -c "dev.goldcoders.bir/agent-token" "$FAKE_LOG")" = "$1" ]' _ "$writes_after"
started=$SECONDS
end_watcher "$launcher"
wait "$watcher" 2>/dev/null
check "the watcher ends when the launcher ends" [ $((SECONDS - started)) -lt 10 ]
rm -f "$work/am-started" "$work/curpid" "$work/nextpid"; : >"$FAKE_LOG"; : >"$work/writes"; rm -f "$work/pidof-calls"

# A device that goes away mid-watch ends the watcher even while the launcher lives on.
printf '222\n' >"$work/curpid"
hold_open &
launcher=$!
GPUI_AGENT_TOKEN=t "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347 &
watcher=$!
while [ ! -s "$work/pidof-calls" ]; do sleep 0.05; done
: >"$work/device-gone"
started=$SECONDS
wait "$watcher" 2>/dev/null
check "a gone device ends the watcher" [ $((SECONDS - started)) -lt 10 ]
kill "$launcher" 2>/dev/null; rm -f "$work/device-gone" "$work/curpid" "$work/am-started"; : >"$FAKE_LOG"; : >"$work/writes"; rm -f "$work/pidof-calls"

# A mock e2e first launch: even the first pid observed after installation is nsh's own launch without extras,
# so the watcher prepares the device folder and dev.env and relaunches it instead of waiting for a pid change.
rm -f "$work/device-dir-made" "$work/dev-env-written"
hold_open &
launcher=$!
# nsh's own launch appears after the watcher's first force-stop of whatever was running before.
simulate_launch 333
E2E_ANDROID_DEVICE_DIR=/data/data/com.longbridge.nsh.host/files/nsh/dev.goldcoders.bir/test-data/e2e-run E2E_ANDROID_DEV_ENV=$'EBIR_TEST_ENV=1\nBIR_DEVICE_DIR=/data/data/com.longbridge.nsh.host/files/nsh/dev.goldcoders.bir/test-data/e2e-run\n' GPUI_AGENT_TOKEN=t "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347 &
watcher=$!
check "a mock run's first pid is relaunched" wait_for "$work/am-started"
check "after the device folder was made" bash -c 'mkdir_line=$(grep -n "mkdir -p /data/data/.*e2e-run" "$FAKE_LOG" | head -1 | cut -d: -f1); am_line=$(grep -n "am start" "$FAKE_LOG" | head -1 | cut -d: -f1); [ -n "$mkdir_line" ] && [ -n "$am_line" ] && [ "$mkdir_line" -lt "$am_line" ]'
check "and the private dev.env was written" [ -e "$work/dev-env-written" ]
end_watcher "$launcher"
wait "$watcher" 2>/dev/null
rm -f "$work/am-started" "$work/curpid" "$work/nextpid"; : >"$FAKE_LOG"; : >"$work/writes"; rm -f "$work/pidof-calls"

# A first install in a mock e2e run: even when no pid is ever observed, the watcher relaunches once the host
# appears and the private folder is ready; nsh's first launch cannot already have the extras.
rm -f "$work/installed" "$work/device-dir-made" "$work/dev-env-written"
hold_open &
launcher=$!
# the install lands only once the first probe has fully run — a probe logs before it answers, so one line
# is not enough on a slow bridge: the install would already be there for the first answer, and the watcher
# would never see the uninstalled state this scenario is about.
# the install lands only once the first run-as probe has fully run: the probes are serial and each logs
# before it answers, so the second probe's line proves the first answer is in — the install must not reach
# that first answer, or the watcher never sees the uninstalled state this scenario is about. get-state
# lines interleave, so only the probe lines themselves count.
(while [ "$(grep -c "run-as com.longbridge.nsh.host true" "$FAKE_LOG" 2>/dev/null)" -lt 2 ]; do sleep 0.05; done; touch "$work/installed") &
E2E_ANDROID_DEVICE_DIR=/data/data/com.longbridge.nsh.host/files/nsh/dev.goldcoders.bir/test-data/e2e-run E2E_ANDROID_DEV_ENV=$'EBIR_TEST_ENV=1\nBIR_DEVICE_DIR=/data/data/com.longbridge.nsh.host/files/nsh/dev.goldcoders.bir/test-data/e2e-run\n' GPUI_AGENT_TOKEN=t "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347 &
watcher=$!
check "a mock first install is relaunched without a pid" wait_for "$work/am-started"
check "its device folder was made first" bash -c 'mkdir_line=$(grep -n "mkdir -p /data/data/.*e2e-run" "$FAKE_LOG" | head -1 | cut -d: -f1); am_line=$(grep -n "am start" "$FAKE_LOG" | head -1 | cut -d: -f1); [ -n "$mkdir_line" ] && [ -n "$am_line" ] && [ "$mkdir_line" -lt "$am_line" ]'
check "the data-plane token is written where the rooms-mode app reads it" [ -e "$work/device-agent-token" ]
end_watcher "$launcher"
wait "$watcher" 2>/dev/null
check "the data-plane token is written once, not rewritten every poll" bash -c '[ "$(grep -c "test-data/e2e-run/agent-token" "$FAKE_LOG")" -eq 1 ]'
check "the window token is rewritten after the first process stops" python3 "$work/token-order.py" "$FAKE_LOG"
check "the first process is stopped before that token is written" bash -c 'stop_line=$(grep -n "am force-stop" "$FAKE_LOG" | head -1 | cut -d: -f1); token_line=$(grep -n "test-data/e2e-run/agent-token" "$FAKE_LOG" | head -1 | cut -d: -f1); am_line=$(grep -n "am start" "$FAKE_LOG" | head -1 | cut -d: -f1); [ -n "$stop_line" ] && [ -n "$token_line" ] && [ -n "$am_line" ] && [ "$stop_line" -lt "$token_line" ] && [ "$token_line" -lt "$am_line" ]'
check "the window token is written only before the two agent launches" bash -c '[ "$(grep -c "files/gpui-agent-token" "$FAKE_LOG")" -eq 2 ]'
rm -f "$work/am-started"; : >"$FAKE_LOG"; : >"$work/writes"; rm -f "$work/pidof-calls"; touch "$work/installed"

# No host ever comes up while the launcher lives: nothing is launched.
hold_open &
launcher=$!
NSH_AGENT_TOKEN_TRIES=4 NSH_AGENT_TOKEN_PAUSE=0.01 GPUI_AGENT_TOKEN=t "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347
check "no host means no relaunch" [ ! -e "$work/am-started" ]
kill "$launcher" 2>/dev/null; rm -f "$work/am-started"; : >"$FAKE_LOG"

# The launcher dies mid-watch: the job removes the forwards it made.
printf '222\n' >"$work/curpid"
hold_open &
launcher=$!
(while [ ! -s "$FAKE_LOG" ]; do sleep 0.05; done; kill "$launcher") &
NSH_AGENT_TOKEN_TRIES=100 "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347
check "a dead launcher removes both forwards" bash -c 'grep -q "forward --remove tcp:17421" "$FAKE_LOG" && grep -q "forward --remove tcp:17422" "$FAKE_LOG"'
rm -f "$work/curpid"

# A launcher that dies before the host installs removes nothing it did not create.
rm -f "$work/installed"; : >"$FAKE_LOG"
hold_open &
launcher=$!
(while [ ! -s "$FAKE_LOG" ]; do sleep 0.05; done; kill "$launcher") &
NSH_AGENT_TOKEN_TRIES=100 "$handoff" plug "$plugsdk/adb" R58M123 "$launcher" 17421 8347
check "a launch that never installed removes no forwards" bash -c '! grep -q "forward --remove" "$FAKE_LOG"'

exit "$failed"
