#!/usr/bin/env bash
# Drives the Linux lock proof (agent-recipes/e2e/lock-linux.json): a private dbus-daemon stands in as the
# system bus (a container or headless host has no logind and no real system bus; glib honours
# DBUS_SYSTEM_BUS_ADDRESS), the app follows XDG_SESSION_ID=e2elock's session object, and this script emits the
# same org.freedesktop.login1.Session.Lock signal the desktop's locker would, after the first recipe passes.
# Proof of run-20261203-main/: the lock suite and the close-and-reopen drive below.
set -uo pipefail
cd "$(dirname "$0")/../../.."
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 XDG_SESSION_ID=e2elock GSK_RENDERER=cairo
unset BIR_AUTH_BYPASS

# A private session-type daemon as the system bus: nothing else is on it, so the only Lock notice is this one.
DBUS_SYSTEM_BUS_ADDRESS="$(dbus-daemon --session --print-address=1 --fork --print-pid=1 2>/dev/null | head -1)"
export DBUS_SYSTEM_BUS_ADDRESS DBUS_SESSION_BUS_ADDRESS="$DBUS_SYSTEM_BUS_ADDRESS"
echo "private system bus: $DBUS_SYSTEM_BUS_ADDRESS"

emit_lock() {
  dbus-send --system --type=signal /org/freedesktop/login1/session/e2elock org.freedesktop.login1.Session.Lock
}

before="$(ls -dt ~/BuwizNsh/evidence/e2e/linux-* 2>/dev/null | head -1 || true)"
xvfb-run -a just e2e linux lock-linux --accounts mock &
run_pid=$!

folder=""
for _ in $(seq 1 240); do
  sleep 5
  [ -n "$folder" ] || folder="$(ls -dt ~/BuwizNsh/evidence/e2e/linux-* 2>/dev/null | grep -vx "$before" | head -1 || true)"
  if [ -n "$folder" ] && grep -q $'^[^\t]*\trecipe\tsign-in-mock-fresh\tpass' "$folder/run.log" 2>/dev/null; then break; fi
  kill -0 $run_pid 2>/dev/null || break
done
# The lock-linux recipe's first step still has to see the pre-lock screen: the first notice goes out a few
# seconds after the sign-in passes, inside the second step's long owner-lock-page wait.
sleep 10
for _ in $(seq 1 20); do
  kill -0 $run_pid 2>/dev/null || break
  emit_lock
  sleep 3
  [ -n "$folder" ] && grep -q $'^[^\t]*\trecipe\tlock-linux\t' "$folder/run.log" 2>/dev/null && break
done
wait $run_pid
