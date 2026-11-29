#!/usr/bin/env bash
# The Android half of `just nsh-run-agent`: which adb and which device, and the hand-off of both planes' tokens.
#
#   android-handoff.sh device                              prints adb's path, then the device's serial
#   android-handoff.sh token ADB SERIAL PID                keeps $GPUI_AGENT_TOKEN in the host's private files on
#                                                          SERIAL (the data plane's agent-token and the window
#                                                          plane's gpui-agent-token), for as long as the
#                                                          launcher (PID) lives
#   android-handoff.sh plug ADB SERIAL PID PORT DEVPORT    forwards both plane ports and keeps them re-asserted
#                                                          while the launcher lives (adb drops them when a
#                                                          device's transport resets); relaunches the host once
#                                                          its first process is up: the window plane's switch
#                                                          and address go as intent extras, over the same
#                                                          dev-server url `nsh run` launched it with
#
# adb is the SDK's own, found as nsh finds the SDK (crates/nsh-cli/src/android.rs, Sdk::find): ANDROID_HOME, else
# ANDROID_SDK_ROOT, else Android Studio's default place. The device is the one nsh launches on: the first that
# `adb devices` lists as `device`. nsh takes no serial, so an ANDROID_SERIAL naming another device is refused here, before
# anything is built: the token would go to a device the app is not started on.
set -euo pipefail

host=com.longbridge.nsh.host
dir=files/nsh/dev.goldcoders.bir

fail() {
    echo "nsh-run-agent: $*" >&2
    exit 1
}

case "${1:-}" in
device)
    sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
    if [ -z "$sdk" ]; then
        if [ -n "${LOCALAPPDATA:-}" ]; then sdk="$LOCALAPPDATA/Android/Sdk"; else sdk="$HOME/Library/Android/sdk"; fi
    fi
    [ -d "$sdk" ] || fail "Android SDK not found at $sdk: install it and set ANDROID_HOME"
    adb="$sdk/platform-tools/adb"
    [ -x "$adb" ] || [ ! -x "$adb.exe" ] || adb="$adb.exe"
    [ -x "$adb" ] || fail "no adb at $adb: install the SDK's platform-tools"
    "$adb" version >/dev/null 2>&1 || fail "$adb does not run"
    serial="$("$adb" devices | awk -F '\t' 'NR > 1 && $2 == "device" { print $1; exit }')"
    [ -n "$serial" ] || fail "no Android device or emulator connected (see \`adb devices\`)"
    if [ -n "${ANDROID_SERIAL:-}" ] && [ "$ANDROID_SERIAL" != "$serial" ]; then
        fail "ANDROID_SERIAL is $ANDROID_SERIAL, but nsh launches on $serial (the first device \`adb devices\` lists): disconnect the others"
    fi
    printf '%s\n%s\n' "$adb" "$serial"
    ;;
token)
    adb="$2" serial="$3" launcher="$4"
    [ -n "${GPUI_AGENT_TOKEN:-}" ] || fail "set GPUI_AGENT_TOKEN first"
    tries="${NSH_AGENT_TOKEN_TRIES:-1800}"
    for _ in $(seq "$tries"); do
        # A launch that failed or was cancelled installs nothing more: stop, and leave the device as it is.
        kill -0 "$launcher" 2>/dev/null || exit 0
        if "$adb" -s "$serial" shell run-as "$host" true >/dev/null 2>&1; then
            printf %s "$GPUI_AGENT_TOKEN" | "$adb" -s "$serial" shell -T "run-as $host sh -c 'umask 077 && mkdir -p $dir && cat > $dir/agent-token.new && mv $dir/agent-token.new $dir/agent-token'" && exit 0
        fi
        sleep "${NSH_AGENT_TOKEN_PAUSE:-0.5}"
    done
    fail "the data plane's token was not stored on $serial (is the host installed?)"
    ;;
plug)
    adb="$2" serial="$3" launcher="$4" port="$5" devport="$6"
    [ -n "${GPUI_AGENT_TOKEN:-}" ] || fail "set GPUI_AGENT_TOKEN first"
    tries="${NSH_AGENT_TOKEN_TRIES:-1800}"
    seen_pid="__unset__" window_token="" forwarded="" relaunched=""
    i=0
    while [ "$i" -lt "$tries" ]; do
        i=$((i + 1))
        if ! kill -0 "$launcher" 2>/dev/null; then
            # The run ended before the relaunch: only forwards this watcher made are removed — a stale one may
            # belong to another run.
            if [ -n "$forwarded" ]; then
                "$adb" -s "$serial" forward --remove "tcp:$port" >/dev/null 2>&1 || true
                "$adb" -s "$serial" forward --remove "tcp:$((port + 1))" >/dev/null 2>&1 || true
            fi
            exit 0
        fi
        if "$adb" -s "$serial" shell run-as "$host" true >/dev/null 2>&1; then
            # The planes' clients reach the host over forwarded loopback: set them up as soon as it is installed.
            "$adb" -s "$serial" forward "tcp:$port" "tcp:$port" >/dev/null 2>&1 || true
            "$adb" -s "$serial" forward "tcp:$((port + 1))" "tcp:$((port + 1))" >/dev/null 2>&1 || true
            # The dev-server reverse is `nsh run`'s, but the same transport reset drops it and the app then shows
            # the reconnecting banner over the nav strip: keep it re-asserted too (idempotent while it lives).
            "$adb" -s "$serial" reverse "tcp:$devport" "tcp:$devport" >/dev/null 2>&1 || true
            forwarded=1
            # The window plane's token sits in files/ until the relaunched process reads and deletes it; the
            # first launch has no agent extras, so it returns from AgentBridge.agentConfig before reaching it.
            if [ -z "$window_token" ]; then
                if printf %s "$GPUI_AGENT_TOKEN" | "$adb" -s "$serial" shell -T "run-as $host sh -c 'umask 077 && cat > files/gpui-agent-token.new && mv files/gpui-agent-token.new files/gpui-agent-token'" >/dev/null 2>&1; then
                    window_token=1
                fi
            fi
            # `nsh run` launches with `am start -S`: the process it starts has a pid this watcher has not seen
            # before — whether none ran or a stale host's was force-stopped (the down phase is shorter than a
            # poll, so pidof can miss it). The first pid observed could still be a stale host; a new one is
            # always `nsh run`'s own launch.
            pid="$("$adb" -s "$serial" shell pidof "$host" 2>/dev/null | tr -d '[:space:]' || true)"
            if [ "$seen_pid" = "__unset__" ]; then
                seen_pid="$pid"
            elif [ -n "$pid" ] && [ "$pid" != "$seen_pid" ] && [ -z "$relaunched" ]; then
                # The window plane reads its switch and address from the launch intent's extras (AgentBridge
                # .agentConfig): nsh's first launch carried none. Relaunch the activity on the same dev-server
                # url — -S force-stops the first process.
                "$adb" -s "$serial" shell am start -S \
                    -n "$host/com.longbridge.nsh.DevActivity" \
                    --es url "ws://127.0.0.1:$devport/ws" \
                    --es GPUI_AGENT 1 \
                    --es GPUI_AGENT_ADDR "127.0.0.1:$port" >/dev/null 2>&1 || true
                # The data plane's settings are in dev.env, so the first launch can consume the token the
                # installer writer already stored. Put it back only after that process is force-stopped; the
                # relaunched process's take_token waits for it.
                printf %s "$GPUI_AGENT_TOKEN" | "$adb" -s "$serial" shell -T "run-as $host sh -c 'umask 077 && mkdir -p $dir && cat > $dir/agent-token.new && mv $dir/agent-token.new $dir/agent-token'" >/dev/null 2>&1 || true
                relaunched=1
            fi
            # adb drops a device's forwards when its transport resets (a loaded emulator's adbd can do this
            # mid-run): once the relaunch is done this watcher's remaining job is the forwards, so it lives as
            # long as the launcher and the tries bound no longer applies.
            if [ -n "$relaunched" ]; then i=0; fi
        fi
        sleep "${NSH_AGENT_TOKEN_PAUSE:-0.5}"
    done
    exit 0
    ;;
*)
    fail "android-handoff.sh: device | token ADB SERIAL PID | plug ADB SERIAL PID PORT DEVPORT"
    ;;
esac
