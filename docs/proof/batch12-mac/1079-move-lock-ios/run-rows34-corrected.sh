#!/usr/bin/env bash
set -u
ROOT=$HOME/proofs/1079-move-lock-ios; HEADREPO=$HOME/repos/ebirforms-1079
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin" NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 E2E_LEGACY_PAD_BYTES=100000000 E2E_AUDIT_DEVICE_DIR=1
unset BIR_AUTH_BYPASS
IPHONE=E007B413-C409-4BF2-ABBC-D4B04B4276EE; IPAD=9A16965C-46EA-41FF-8219-884DE4F929D4
bootone(){ xcrun simctl shutdown all >/dev/null 2>&1||true; xcrun simctl boot "$1" >/dev/null 2>&1||true; open -a Simulator >/dev/null 2>&1||true; }
forewatch(){ local udid="$1" log="$2" runlog="$3"; ( for i in $(seq 1 1200); do grep -q "ios-system.*background" "$runlog" 2>/dev/null && break; sleep 0.1; done; echo "$(date -u +%FT%TZ) first-background-seen" >>"$log"; sleep 30; echo "$(date -u +%FT%TZ) launch-foreground" >>"$log"; xcrun simctl launch "$udid" com.longbridge.nsh.host >>"$log" 2>&1; echo rc=$? >>"$log" ) >/dev/null 2>&1 & echo $!; }
killwatch(){ local udid="$1" log="$2"; ( for i in $(seq 1 2400); do dir=$(ls -td $HOME/BuwizNsh/agents/e2e-ios-* 2>/dev/null|head -1||true); rf=""; [ -n "$dir" ]&&rf=$(find "$dir/rooms" -name bir_data.db 2>/dev/null|head -1||true); if [ -n "$rf" ]; then size=$(stat -f%z "$rf" 2>/dev/null||echo 0); if [ "$size" -gt 20000000 ]; then echo "$(date -u +%FT%TZ) terminating size=$size" >>"$log"; xcrun simctl terminate "$udid" com.longbridge.nsh.host >>"$log" 2>&1; echo rc=$? >>"$log"; exit 0; fi; fi; sleep 0.05; done; echo no-copy >>"$log" ) >/dev/null 2>&1 & echo $!; }
runone(){ local suite="$1" udid="$2" out="$3" mode="$4"; bootone "$udid"; mkdir -p "$out"; echo "=== $(date -u +%FT%TZ) $out ===" >>"$ROOT/corrected.log"; pid=""; [ "$mode" = fore ]&&pid=$(forewatch "$udid" "$out/foreground-watch.log" "$out/run.log"); [ "$mode" = kill ]&&pid=$(killwatch "$udid" "$out/killwatch.log"); (cd "$HEADREPO" && just e2e ios "$suite" --accounts mock --out "$out") >"$out.console.log" 2>&1; rc=$?; [ -n "$pid" ]&&kill "$pid" 2>/dev/null||true; echo "$rc" >"$out.exitcode"; echo "=== done rc=$rc $out ===" >>"$ROOT/corrected.log"; }
runone 1079-move-background-suite "$IPHONE" "$ROOT/row3/iphone-corrected-run1" fore
runone 1079-move-background-suite "$IPAD" "$ROOT/row3/ipad-corrected-run1" fore
for r in 1 2 3; do runone 1079-move-kill-suite "$IPHONE" "$ROOT/row4/iphone-run$r" kill; done
