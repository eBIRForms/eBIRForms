#!/usr/bin/env bash
set -u
REPO=$HOME/repos/ebirforms-lockmain
ROOT="${ROOT1070:-$HOME/proofs/lock-sweep-ios/1070-c32b}"
udid="$1"; suite="$2"; label="$3"; trigger="$4"; cardx="${5:-auto}"; cardy="${6:-auto}"
out="$ROOT/$label"
rm -rf "$out"; mkdir -p "$out"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
if [ "${FACEID:-0}" = 1 ]; then export SIMCTL_CHILD_EBIR_TEST_OS_LOGIN=1; fi
unset BIR_AUTH_BYPASS
# Exactly one booted Simulator: nsh-run-agent/gpui-agent do not take this wrapper's UDID,
# so a second booted device can steal the run. Shut every other booted simulator down first.
for other in $(xcrun simctl list devices booted | sed -n 's/.*(\([0-9A-F-]*\)) (Booted).*/\1/p'); do
  if [ "$other" != "$udid" ]; then xcrun simctl shutdown "$other" >/dev/null 2>&1 || true; fi
done
# Keep the target booted between independent scratch-data runs; boot is idempotent.
xcrun simctl boot "$udid" >/dev/null 2>&1 || true
open -a Simulator >/dev/null 2>&1 || true
facepid=''
if [ "${FACEID_MENU:-0}" = 1 ]; then $HOME/proofs/lock-sweep-ios/faceid-menu-loop.sh "$udid" "$out" "$label" & facepid=$!; elif [ "${FACEID:-0}" = 1 ]; then $HOME/proofs/lock-sweep-ios/faceid-match-loop.sh "$udid" "$out" "$label" & facepid=$!; fi
BACKGROUND_SECONDS="${BACKGROUND_SECONDS:-30}" CARDX="$cardx" CARDY="$cardy" $HOME/proofs/lock-sweep-ios/lifecycle-actor-multi.sh "$udid" "$out" "$trigger" "$label" & actor=$!
mockargs=()
if [ -n "${MOCK_STATE:-}" ]; then mockargs=(--mock-state "$MOCK_STATE"); fi
(cd "$REPO" && just e2e ios "$suite" --accounts mock "${mockargs[@]}" ${ALLOW_SEND:+--allow-send} --out "$out") >"$out.console.log" 2>&1
rc=$?
kill "$actor" >/dev/null 2>&1 || true
echo "$rc" > "$out.exitcode"
if [ -n "$facepid" ]; then kill "$facepid" >/dev/null 2>&1 || true; fi
echo "$suite $label rc=$rc"
