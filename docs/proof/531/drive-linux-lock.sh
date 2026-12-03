#!/usr/bin/env bash
# Drives the Linux screen-lock proof of accounts/linux-lock-group. The suite agent-recipes/e2e/lock-linux.json
# signs in over the loopback mock account server, sets the invented test PIN, then waits for the lock page and
# opens it with the PIN. The lock notice itself is this script's part: a headless host has no graphical logind
# session for `loginctl lock-session` (loginctl: "No sessions"), so once the PIN is set it emits the same
# org.freedesktop.login1.Session.Lock signal the desktop's locker emits, on the session object the app follows
# (XDG_SESSION_ID=e2elock). Method and limit: docs/dev/linux-lock.md.
set -euo pipefail
cd "$(dirname "$0")/../../.."

emit_lock() {
  dbus-send --system --type=signal /org/freedesktop/login1/session/e2elock org.freedesktop.login1.Session.Lock
}

before=$(ls -dt ~/BuwizNsh/evidence/e2e/linux-* 2>/dev/null | head -1 || true)

# On a host that already provides the display (the recording wrapper sets DISPLAY to its own Xvfb) the suite
# uses it as-is; headless it starts its own Xvfb.
if [ -n "${DISPLAY:-}" ]; then xvfb=(); elif [ -n "${XVFB_SERVER_NUM:-}" ]; then xvfb=(xvfb-run --server-num="$XVFB_SERVER_NUM" --server-args="-screen 0 1280x900x24"); else xvfb=(xvfb-run -a); fi
XDG_SESSION_ID=e2elock GSK_RENDERER=cairo \
  "${xvfb[@]}" just e2e linux lock-linux --accounts mock &
run_pid=$!

# Emit the lock notice once the PIN is set: the suite's sign-in recipe passing is the marker (the PIN is set inside sign-in). Loop a few times
# so the notice lands inside the lock-linux recipe's wait window whatever the timing; extra notices can only
# ever re-lock, which is the safe direction.
folder=""
for _ in $(seq 1 240); do
  sleep 5
  [ -n "$folder" ] || folder=$(ls -dt ~/BuwizNsh/evidence/e2e/linux-* 2>/dev/null | grep -vx "$before" | head -1 || true)
  [ -n "$folder" ] || folder=$(ls -dt ~/BuwizNsh/evidence/e2e/linux-* 2>/dev/null | head -1 || true)
  if [ -n "$folder" ] && grep -q $'^[^\t]*\trecipe\tsign-in-mock-fresh\tpass' "$folder/run.log" 2>/dev/null; then
    break
  fi
  kill -0 $run_pid 2>/dev/null || break
done

if [ -n "$folder" ] && grep -q $'^[^\t]*\trecipe\tsign-in-mock-fresh\tpass' "$folder/run.log" 2>/dev/null; then
  for _ in $(seq 1 20); do
    kill -0 $run_pid 2>/dev/null || break
    emit_lock || true
    sleep 3
    grep -q $'^[^\t]*\trecipe\tlock-linux\t' "$folder/run.log" 2>/dev/null && break
  done
  echo "lock notices emitted; run folder $folder"
else
  echo "set-pin never passed; no notice emitted" >&2
fi
wait $run_pid || true
echo "driver done; evidence in ${folder:-unknown}"
