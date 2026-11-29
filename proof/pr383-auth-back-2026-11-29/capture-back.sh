#!/usr/bin/env bash
# Capture one gpui-agent semantic system-Back press: screenshots before/after and an adb screenrecord.
# Args: LABEL CASE DEVPORT TOKENFILE
set -u
label="$1" name="$2" devport="$3" tokenfile="$4"
root="$(cd "$(dirname "$0")" && pwd)"; adb="$(cat "$root/run/adb")" serial="$(cat "$root/run/serial")" host=com.longbridge.nsh.host
export GPUI_AGENT_TOKEN="$(cat "$tokenfile")"; addr=127.0.0.1:17421
mkdir -p "$root/shots" "$root/video" "$root/run"
$adb -s $serial reverse tcp:$devport tcp:$devport >/dev/null 2>&1 || true
$adb -s $serial reverse tcp:3008 tcp:3008 >/dev/null 2>&1 || true
$adb -s $serial forward tcp:17421 tcp:17421 >/dev/null 2>&1 || true
$adb -s $serial forward tcp:17422 tcp:17422 >/dev/null 2>&1 || true
$adb -s $serial exec-out screencap -p > "$root/shots/$label-$name-before.png" 2>/dev/null || true
gpui-agent snapshot --addr "$addr" > "$root/run/$label-$name-before.snapshot.json" 2>/dev/null || true
$adb -s $serial shell "rm -f /sdcard/$label-$name.mp4; screenrecord --time-limit 25 /sdcard/$label-$name.mp4" >/dev/null 2>&1 & rec=$!
sleep 1
gpui-agent system back --addr "$addr" > "$root/run/$label-$name.system-back.json" 2>&1 || true
sleep 4
sp=$($adb -s $serial shell pidof screenrecord 2>/dev/null | tr -d '\r' | awk '{print $1}')
[ -n "$sp" ] && $adb -s $serial shell kill -2 "$sp" >/dev/null 2>&1 || true
for _ in 1 2 3 4 5 6 7 8 9 10; do kill -0 "$rec" 2>/dev/null || break; sleep .3; done
kill "$rec" 2>/dev/null || true; wait "$rec" 2>/dev/null || true
$adb -s $serial pull "/sdcard/$label-$name.mp4" "$root/video/$label-$name.mp4" >/dev/null 2>&1 || true
$adb -s $serial shell rm -f "/sdcard/$label-$name.mp4" >/dev/null 2>&1 || true
$adb -s $serial exec-out screencap -p > "$root/shots/$label-$name-after.png" 2>/dev/null || true
# Tunnels can drop while the surface reconnects; restore before semantic observation.
$adb -s $serial reverse tcp:$devport tcp:$devport >/dev/null 2>&1 || true
$adb -s $serial reverse tcp:3008 tcp:3008 >/dev/null 2>&1 || true
$adb -s $serial forward tcp:17421 tcp:17421 >/dev/null 2>&1 || true
$adb -s $serial forward tcp:17422 tcp:17422 >/dev/null 2>&1 || true
sleep 1
gpui-agent snapshot --addr "$addr" > "$root/run/$label-$name-after.snapshot.json" 2>/dev/null || true
focus=$($adb -s $serial shell dumpsys window 2>/dev/null | grep mCurrentFocus | head -1)
case "$focus" in *"$host"*) foreground=1;; *) foreground=;; esac
if [ -z "$foreground" ]; then obs=left-app; else obs=other-or-unchanged; for id in gate-start gate-email-page gate-code-page setup-card setup-pin-card setup-key-card; do
  if timeout 3 gpui-agent wait-until --id "$id" --timeout-ms 900 --addr "$addr" >/dev/null 2>&1; then obs="$id"; break; fi
done; fi
printf '%s\t%s\n' "$name" "$obs" | tee -a "$root/results-$label.tsv"
