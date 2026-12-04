#!/usr/bin/env bash
# User-like Simulator menu substitute: press Features > Face ID > Enrolled once, then press
# Features > Face ID > Matching Face in a loop so any real LAContext sheet is answered.
set -u
udid="$1"; out="$2"; label="$3"
mkdir -p "$out/lifecycle"
log="$out/lifecycle/$label-faceid-menu.log"
click_face_menu() {
 osascript <<OSA >/dev/null 2>&1
tell application "System Events"
 tell process "Simulator"
  click menu item "$1" of menu of menu item "Face ID" of menu "Features" of menu bar item "Features" of menu bar 1
 end tell
end tell
OSA
}
{
 echo "$(date -u +%FT%TZ) enroll-menu-click"
 click_face_menu Enrolled
 echo "$(date -u +%FT%TZ) match-menu-loop-start"
 for n in $(seq 1 240); do
  click_face_menu "Matching Face"
  sleep 0.7
 done
 echo "$(date -u +%FT%TZ) match-menu-loop-end"
} >"$log" 2>&1
