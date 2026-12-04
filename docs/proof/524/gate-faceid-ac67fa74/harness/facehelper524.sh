#!/bin/bash
mode=$1; flag=$2; out=$3
click_face() {
 osascript <<EOF >/dev/null 2>&1
tell application "System Events" to tell process "Simulator"
 click menu item "$1" of menu of menu item "Face ID" of menu "Features" of menu bar item "Features" of menu bar 1
end tell
EOF
}
echo start >>"$out"
while true; do
 item="Matching Face"
 if [ "$mode" = nonmatch ] && [ -s "$flag" ]; then item="Non-matching Face"; fi
 click_face "$item"
 echo "$(date +%H:%M:%S) $item" >>"$out"
 sleep 0.7
done
