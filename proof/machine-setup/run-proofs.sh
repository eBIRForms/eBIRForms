#!/usr/bin/env bash
set -uo pipefail

ROOT=/Users/devin/repos/buwiz-forms
NSH=/Users/devin/repos/nsh
OUT=/Users/devin/machine-proof
LOGS="$OUT/logs"
mkdir -p "$LOGS"
cd "$ROOT" || exit 1

export PATH="/opt/homebrew/opt/rustup/bin:$HOME/BuwizNsh/tools/bin:$PATH"
export CARGO_INCREMENTAL=0
export CARGO_TARGET_DIR="$HOME/BuwizNsh/target-nsh"
export BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_AUTH_BYPASS=1 BIR_SFTP_DRY_RUN=1
unset BIR_SFTP_LIVE

APP_COMMIT=$(git rev-parse HEAD)
NSH_COMMIT=$(git -C "$NSH" rev-parse HEAD)
{
  echo "machine-proof run: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "buwiz-forms commit: $APP_COMMIT"
  echo "nsh commit: $NSH_COMMIT"
  echo "nsh version: $(nsh --version 2>&1)"
  echo "CARGO_TARGET_DIR: $CARGO_TARGET_DIR"
  echo "safety: BUWIZ_NO_KEYCHAIN=$BUWIZ_NO_KEYCHAIN EBIR_TEST_ENV=$EBIR_TEST_ENV BIR_AUTH_BYPASS=$BIR_AUTH_BYPASS BIR_SFTP_DRY_RUN=$BIR_SFTP_DRY_RUN"
} | tee "$LOGS/provenance.log"

run_logged() {
  local name="$1"
  shift
  echo
  echo "===== $name: $* ====="
  "$@" 2>&1 | tee "$LOGS/$name.log"
  local rc=${PIPESTATUS[0]}
  echo "$rc" > "$LOGS/$name.status"
  echo "===== $name exit: $rc ====="
  return 0
}

run_logged nsh-check just nsh-check
run_logged nsh-build just nsh-build

SIM_LOG="$LOGS/iphone-simulator.log"
SIM_STATUS="$LOGS/iphone-simulator.status"
SHOT="$OUT/iphone-17-pro-booted.png"
UDID="405F45A9-B471-47B7-A5D9-E545EA624713"
echo
echo "===== iphone-simulator: boot iPhone 17 Pro and screenshot =====" | tee "$SIM_LOG"
xcrun simctl shutdown all >>"$SIM_LOG" 2>&1
xcrun simctl boot "$UDID" >>"$SIM_LOG" 2>&1
boot_rc=$?
if [ "$boot_rc" -eq 0 ]; then
  open -a Simulator >/dev/null 2>&1 || true
  xcrun simctl bootstatus "$UDID" -b >>"$SIM_LOG" 2>&1
  boot_rc=$?
fi
if [ "$boot_rc" -eq 0 ]; then
  sleep 2
  xcrun simctl io booted screenshot "$SHOT" >>"$SIM_LOG" 2>&1
  shot_rc=$?
else
  shot_rc=$boot_rc
fi
echo "$shot_rc" > "$SIM_STATUS"
echo "===== iphone-simulator exit: $shot_rc =====" | tee -a "$SIM_LOG"

echo
echo "PROOF SUMMARY"
for name in nsh-check nsh-build iphone-simulator; do
  printf '%s=%s\n' "$name" "$(cat "$LOGS/$name.status" 2>/dev/null || echo missing)"
done
echo "screenshot: $SHOT"
echo "proof complete: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
echo done > "$OUT/proof-done"
