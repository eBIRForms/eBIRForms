#!/usr/bin/env bash
set -u
REPO=$HOME/repos/ebirforms-1079
ROOT=$HOME/proofs/1079-move-lock-ios
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
unset BIR_AUTH_BYPASS
cd "$REPO" || exit 1
runone() {
 local label="$1" udid="$2" rep="$3"
 xcrun simctl shutdown all >/dev/null 2>&1 || true
 xcrun simctl boot "$udid" >/dev/null 2>&1 || true
 open -a Simulator >/dev/null 2>&1 || true
 out="$ROOT/row1/$label/run$rep"
 mkdir -p "$out"
 echo "=== $(date -u +%Y-%m-%dT%H:%M:%SZ) row1 $label run$rep ===" >> "$ROOT/row1.log"
 just e2e ios legacy-unlock-one-pin --accounts mock --out "$out" >"$out.console.log" 2>&1
 echo $? > "$out.exitcode"
 echo "=== done rc=$(cat "$out.exitcode") row1 $label run$rep ===" >> "$ROOT/row1.log"
}
for r in 1 2 3; do runone iphone E007B413-C409-4BF2-ABBC-D4B04B4276EE "$r"; done
for r in 1 2 3; do runone ipad 9A16965C-46EA-41FF-8219-884DE4F929D4 "$r"; done
