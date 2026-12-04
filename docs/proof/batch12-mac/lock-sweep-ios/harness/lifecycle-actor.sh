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
 $HOME/proofs/lock-sweep-ios/cgdrag.py "${HOMEX:-798}" "${HOMEY1:-995}" "${HOMEX:-798}" "${HOMEY2:-285}" >/dev/null 2>&1
 echo "$(date -u +%FT%TZ) home-swipe-drag"
 sleep 0.8
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-10-home.png" >/dev/null 2>&1 || true
 echo "$(date -u +%FT%TZ) background-wait-seconds=${BACKGROUND_SECONDS:-0}"
 sleep "${BACKGROUND_SECONDS:-0}"
 osascript -e 'tell application "Simulator" to activate' -e 'tell application "System Events" to keystroke "h" using {command down,control down,shift down}' >/dev/null 2>&1
 echo "$(date -u +%FT%TZ) switcher-shortcut"
 sleep 0.8
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-20-switcher.png" >/dev/null 2>&1 || true
 if [ "${CARDX:-805}" = manual ]; then
  echo "$(date -u +%FT%TZ) waiting-for-manual-card-tap"
  sleep 12
 else
  echo "$(date -u +%FT%TZ) cgclick-card-before"
  $HOME/proofs/lock-sweep-ios/cgclick.py "${CARDX:-805}" "${CARDY:-610}" 2>&1
  echo "$(date -u +%FT%TZ) cgclick-card-rc=$?"
  sleep 1.0
 fi
 # Read the logical target center resolved by the runner, convert it to this Simulator window's
 # CoreGraphics coordinates, and perform the real OS-level blind tap through the lock page.
 lx=$(grep 'resolve.*\$tapx' "$out/run.log" 2>/dev/null | tail -1 | sed -E 's/.*\$tapx[[:space:]]+([0-9.]+).*/\1/')
 ly=$(grep 'resolve.*\$tapy' "$out/run.log" 2>/dev/null | tail -1 | sed -E 's/.*\$tapy[[:space:]]+([0-9.]+).*/\1/')
 if [ -n "$lx" ] && [ -n "$ly" ]; then
  # Do not guess at transition timing: the runner writes the settled lock/return screenshot only after
  # the page being tested is visibly back. Tap after that proof exists, inside the recipe's tap window.
  for n in $(seq 1 80); do
   compgen -G "$out/0*/slice-2-shots/*lock-settled.png" >/dev/null && break
   compgen -G "$out/0*/slice-2-shots/*after-return.png" >/dev/null && break
   sleep 0.1
  done
  ax=$(awk -v x="$lx" -v x0="${TAPX0:-594}" -v xs="${TAPXS:-1.015}" 'BEGIN{printf "%.0f",x0+x*xs}')
  ay=$(awk -v y="$ly" -v y0="${TAPY0:-136}" -v ys="${TAPYS:-1.007}" 'BEGIN{printf "%.0f",y0+y*ys}')
  echo "$(date -u +%FT%TZ) blindtap-logical=$lx,$ly actual=$ax,$ay after-settled-proof"
  $HOME/proofs/lock-sweep-ios/cgclick.py "$ax" "$ay" >/dev/null 2>&1 || true
 else
  echo "$(date -u +%FT%TZ) blindtap-no-coordinates"
 fi
 sleep 0.8
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-25-blindtap.png" >/dev/null 2>&1 || true
 xcrun simctl io "$udid" screenshot "$out/lifecycle/${label}-30-return.png" >/dev/null 2>&1 || true
} > "$out/lifecycle/$label.log" 2>&1
