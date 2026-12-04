#!/usr/bin/env bash
set -u
REPO=$HOME/repos/ebirforms-lockmain
ROOT=$HOME/proofs/lock-sweep-ios
udid="$1"; label="$2"
out="$ROOT/row1/$label"
rm -rf "$out"; mkdir -p "$out"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
unset BIR_AUTH_BYPASS
xcrun simctl shutdown all >/dev/null 2>&1 || true
xcrun simctl boot "$udid" >/dev/null 2>&1 || true
open -a Simulator >/dev/null 2>&1 || true
$HOME/proofs/lock-sweep-ios/lifecycle-actor.sh "$udid" "$out" '*key-before.png' row1 & actor=$!
(cd "$REPO" && just e2e ios lock-sweep-recovery-suite --accounts mock --out "$out") >"$out.console.log" 2>&1
rc=$?
kill "$actor" >/dev/null 2>&1 || true
echo "$rc" > "$out.exitcode"
echo "$out rc=$rc"
