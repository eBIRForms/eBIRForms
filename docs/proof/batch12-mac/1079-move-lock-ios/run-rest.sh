#!/usr/bin/env bash
set -u
ROOT=$HOME/proofs/1079-move-lock-ios
REPO=$HOME/repos/ebirforms-1079
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 E2E_AUDIT_DEVICE_DIR=1 E2E_LEGACY_PAD_BYTES=0
unset BIR_AUTH_BYPASS
IPHONE=E007B413-C409-4BF2-ABBC-D4B04B4276EE
IPAD=9A16965C-46EA-41FF-8219-884DE4F929D4
bootone() { xcrun simctl shutdown all >/dev/null 2>&1 || true; xcrun simctl boot "$1" >/dev/null 2>&1 || true; open -a Simulator >/dev/null 2>&1 || true; }
runhome() {
 local label="$1" udid="$2" rep="$3"
 bootone "$udid"
 out="$ROOT/row1-asserted/$label/run$rep"
 mkdir -p "$out"
 echo "=== $(date -u +%Y-%m-%dT%H:%M:%SZ) row1-asserted $label run$rep ===" >> "$ROOT/rest.log"
 (cd "$REPO" && just e2e ios 1079-move-home-suite --accounts mock --out "$out") >"$out.console.log" 2>&1
 echo $? > "$out.exitcode"
 echo "=== done rc=$(cat "$out.exitcode") row1-asserted $label run$rep ===" >> "$ROOT/rest.log"
}
echo "waiting for preliminary row1 driver" >> "$ROOT/rest.log"
while pgrep -f 'run-row1.sh' >/dev/null 2>&1; do sleep 5; done
echo "starting asserted row1" >> "$ROOT/rest.log"
for r in 1 2 3; do runhome iphone "$IPHONE" "$r"; done
# iPad row1 already ran three times in row1/ with both taxpayers visible on the larger Home page.
echo "starting rows234" >> "$ROOT/rest.log"
"$ROOT/run-rows234.sh" >> "$ROOT/rows234-driver.log" 2>&1
echo "rest done" >> "$ROOT/rest.log"
