#!/bin/bash
# Lock-sweep driver: private dbus as system bus, xvfb run of one suite, lock emitted when the
# probe recipe starts (or $3 regex in run.log), repeated every 3 s. Usage: drive.sh <suite-file> <outname> [trigger-regex]
set -uo pipefail
SUITE="$1"; OUT="$2"; TRIGGER="${3:-probe	start}"
cd "${SWEEP_TREE:-$(pwd)}"
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 XDG_SESSION_ID=e2elock GSK_RENDERER=cairo CARGO_BUILD_JOBS=4
unset BIR_AUTH_BYPASS
DBUS_SYSTEM_BUS_ADDRESS="$(dbus-daemon --session --print-address=1 --fork --print-pid=1 2>/dev/null | head -1)"
export DBUS_SYSTEM_BUS_ADDRESS DBUS_SESSION_BUS_ADDRESS="$DBUS_SYSTEM_BUS_ADDRESS"
echo "bus: $DBUS_SYSTEM_BUS_ADDRESS"
emit_lock() { dbus-send --system --type=signal /org/freedesktop/login1/session/e2elock org.freedesktop.login1.Session.Lock 2>/dev/null; }
mkdir -p "/home/ubuntu/sweep/out/$OUT"
xvfb-run -a python3 scripts/e2e linux "agent-recipes/e2e/$SUITE" --accounts mock --mock-state /home/ubuntu/rows/mock-state --out "/home/ubuntu/sweep/out/$OUT" --record > "/home/ubuntu/sweep/out/$OUT.driver.log" 2>&1 &
run_pid=$!
# emit lock once the trigger appears, then every 3 s until the run ends
fired=0
while kill -0 $run_pid 2>/dev/null; do
  if [ $fired = 0 ] && ls /home/ubuntu/sweep/out/$OUT/02-*/*.png >/dev/null 2>&1; then
    fired=1
    echo "LOCK EMISSION STARTED $(date -u +%H:%M:%S)" >> "/home/ubuntu/sweep/out/$OUT.driver.log"
  fi
  if [ $fired = 1 ]; then
    if [ "${LOCKONCE:-0}" = 1 ] && [ "${EMITTED:-0}" = 1 ]; then :; else emit_lock; EMITTED=1; fi
  fi
  sleep 2
done
wait $run_pid
echo "DRIVE-$OUT-EXIT-$?"
