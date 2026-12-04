#!/usr/bin/env bash
# Watches for trigger screenshots and performs visible Simulator swipe-up Home -> 30s background -> app-switcher -> card return.
# Repeats for every new matching trigger in one run. Usage: lifecycle-actor-multi.sh UDID OUTDIR TRIGGERGLOB LABEL
set -u
udid="$1"; out="$2"; trigger="$3"; label="$4"
mkdir -p "$out/lifecycle"
log="$out/lifecycle/$label.log"
: > "$log"
seen=' '
cycle=0
geom() {
  osascript -e 'tell application "System Events" to tell process "Simulator" to get {position of window 1, size of window 1}' 2>/dev/null | tr -d ' ' | tr ',' ' '
}
for scan in $(seq 1 24000); do
  f=''
  for cand in $(find "$out" -name "$trigger" 2>/dev/null | sort); do
    case "$seen" in *" $cand "*) ;; *) f="$cand"; break;; esac
  done
  if [ -z "$f" ]; then sleep 0.05; continue; fi
  seen="$seen$f "
  cycle=$((cycle+1))
  suffix=$(printf '%02d' "$cycle")
  {
   echo "$(date -u +%FT%TZ) cycle=$cycle trigger=$f"
   # Visible Simulator Home command (the Home control's keyboard equivalent), not a runner foreground/background verb.
   osascript -e 'tell application "Simulator" to activate' -e 'tell application "System Events" to keystroke "h" using {command down,shift down}' >/dev/null 2>&1
   echo "$(date -u +%FT%TZ) home-keyboard-shortcut"
   sleep 0.8
   xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-${suffix}-10-home.png" >/dev/null 2>&1 || true
   echo "$(date -u +%FT%TZ) background-wait-seconds=${BACKGROUND_SECONDS:-0}"
   sleep "${BACKGROUND_SECONDS:-0}"
   osascript -e 'tell application "Simulator" to activate' -e 'tell application "System Events" to keystroke "h" using {command down,control down,shift down}' >/dev/null 2>&1
   echo "$(date -u +%FT%TZ) switcher-shortcut"
   sleep 0.8
   xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-${suffix}-20-switcher.png" >/dev/null 2>&1 || true
   read wx2 wy2 ww2 wh2 <<EOF
$(geom)
EOF
   if [ "${CARDX:-auto}" = auto ] && [ -n "${ww2:-}" ] && [ -n "${wh2:-}" ]; then
    # Device content is inset inside the simulator chrome/bezel; tap the visible right-hand card in the switcher.
    cx=$(awk -v x="$wx2" -v w="$ww2" 'BEGIN{printf "%.0f",x+w*0.072+w*0.853*0.78}')
    cy=$(awk -v y="$wy2" -v h="$wh2" 'BEGIN{printf "%.0f",y+h*0.071+h*0.905*0.30}')
   else
    cx="${CARDX:-805}"; cy="${CARDY:-610}"
   fi
   echo "$(date -u +%FT%TZ) cgclick-card-before coords=$cx,$cy window=$wx2,$wy2,$ww2,$wh2"
   $HOME/proofs/lock-sweep-ios/cgclick.py "$cx" "$cy" >/dev/null 2>&1 || true
   echo "$(date -u +%FT%TZ) cgclick-card-done"
   sleep 1.2
   xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-${suffix}-30-return.png" >/dev/null 2>&1 || true
  } >> "$log" 2>&1
done
