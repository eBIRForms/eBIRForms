#!/usr/bin/env bash
# Watches for a trigger screenshot, then performs visible Simulator Home -> app-switcher -> return.
# Usage: lifecycle-actor.sh UDID OUTDIR TRIGGERGLOB LABEL
set -u
udid="$1"; out="$2"; trigger="$3"; label="$4"
mkdir -p "$out/lifecycle"
for i in $(seq 1 12000); do
  f=$(find "$out" -name "$trigger" 2>/dev/null | head -1 || true)
  [ -n "$f" ] && break
  sleep 0.05
done
[ -n "${f:-}" ] || { echo "no trigger" > "$out/lifecycle/$label.log"; exit 1; }
{
 echo "$(date -u +%FT%TZ) trigger=$f"
 osascript -e 'tell application "Simulator" to activate' -e 'tell application "System Events" to keystroke "h" using {command down,shift down}' >/dev/null 2>&1
 echo "$(date -u +%FT%TZ) home-shortcut"
 sleep 0.8
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-10-home.png" >/dev/null 2>&1 || true
 osascript -e 'tell application "Simulator" to activate' -e 'tell application "System Events" to keystroke "h" using {command down,control down,shift down}' >/dev/null 2>&1
 echo "$(date -u +%FT%TZ) switcher-shortcut"
 sleep 0.8
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-20-switcher.png" >/dev/null 2>&1 || true
 echo "$(date -u +%FT%TZ) waiting-for-manual-card-tap"
 sleep 12
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-30-return.png" >/dev/null 2>&1 || true
} > "$out/lifecycle/$label.log" 2>&1
