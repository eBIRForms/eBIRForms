#!/usr/bin/env bash
set -u
ROOT=$HOME/proofs/1079-move-lock-ios
HEADREPO=$HOME/repos/ebirforms-1079
BATCHREPO=$HOME/repos/ebirforms-1079-batch
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$HOME/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$HOME/BuwizNsh/tools-88/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export NSH_TOOLS=$HOME/BuwizNsh/tools-88 BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 E2E_LEGACY_PAD_BYTES=100000000 E2E_AUDIT_DEVICE_DIR=1
unset BIR_AUTH_BYPASS
IPHONE=E007B413-C409-4BF2-ABBC-D4B04B4276EE
IPAD=9A16965C-46EA-41FF-8219-884DE4F929D4
bootone() { xcrun simctl shutdown all >/dev/null 2>&1 || true; xcrun simctl boot "$1" >/dev/null 2>&1 || true; open -a Simulator >/dev/null 2>&1 || true; }
copyshots() {
 local udid="$1" prefix="$2"
 (
  copystart=0; lastperiod=-99
  for i in $(seq 1 3000); do
   dir=$(ls -td $HOME/BuwizNsh/agents/e2e-ios-* 2>/dev/null | head -1 || true)
   rf=""
   [ -n "$dir" ] && rf=$(find "$dir/rooms" -name bir_data.db 2>/dev/null | head -1 || true)
   if [ -n "$rf" ]; then
    size=$(stat -f%z "$rf" 2>/dev/null || echo 0)
    now=$(date +%s)
    if [ "$size" -gt 4096 ]; then
     [ "$copystart" = 0 ] && copystart=$now && echo "$(date -u +%FT%TZ) copy-first-seen size=$size file=$rf" >> "${prefix}-copywatch.log"
     elapsed=$((now-copystart))
     if [ $((elapsed-lastperiod)) -ge 3 ] && [ "$elapsed" -le 48 ]; then
      xcrun simctl io "$udid" screenshot "${prefix}-periodic-$(printf %02d "$elapsed")s.png" >/dev/null 2>&1 || true
      echo "$(date -u +%FT%TZ) periodic-${elapsed}s size=$size" >> "${prefix}-copywatch.log"
      lastperiod=$elapsed
     fi
     if [ "$size" -gt 20000000 ] && [ ! -e "${prefix}-copy-mid.png" ]; then echo "$(date -u +%FT%TZ) size=$size mid" >> "${prefix}-copywatch.log"; xcrun simctl io "$udid" screenshot "${prefix}-copy-mid.png" >/dev/null 2>&1 || true; fi
     if [ "$size" -gt 70000000 ] && [ ! -e "${prefix}-copy-late.png" ]; then echo "$(date -u +%FT%TZ) size=$size late" >> "${prefix}-copywatch.log"; xcrun simctl io "$udid" screenshot "${prefix}-copy-late.png" >/dev/null 2>&1 || true; fi
     [ "$elapsed" -gt 50 ] && exit 0
    fi
   fi
   sleep 0.05
  done
 ) >/dev/null 2>&1 & echo $!
}

killwatch() {
 local udid="$1" log="$2"
 (
  for i in $(seq 1 2000); do
   dir=$(ls -td $HOME/BuwizNsh/agents/e2e-ios-* 2>/dev/null | head -1 || true)
   rf=""
   [ -n "$dir" ] && rf=$(find "$dir/rooms" -name bir_data.db 2>/dev/null | head -1 || true)
   if [ -n "$rf" ]; then
    size=$(stat -f%z "$rf" 2>/dev/null || echo 0)
    if [ "$size" -gt 20000000 ]; then
     echo "$(date -u +%FT%TZ) terminating at room copy size=$size file=$rf" >> "$log"
     xcrun simctl terminate "$udid" com.longbridge.nsh.host >> "$log" 2>&1
     echo "terminate_rc=$?" >> "$log"
     exit 0
    fi
   fi
   sleep 0.05
  done
  echo "no copy observed" >> "$log"
 ) >/dev/null 2>&1 & echo $!
}
runsuite() {
 local repo="$1" label="$2" suite="$3" udid="$4" out="$5" watch="$6"
 bootone "$udid"
 mkdir -p "$out"
 echo "=== $(date -u +%Y-%m-%dT%H:%M:%SZ) $label ===" >> "$ROOT/rows234.log"
 pid=""
 shotpid=""
 case "$watch" in shots) pid=$(copyshots "$udid" "$out/working");; kill) pid=$(killwatch "$udid" "$out/killwatch.log"); shotpid=$(copyshots "$udid" "$out/working");; esac
 (cd "$repo" && just e2e ios "$suite" --accounts mock --out "$out") >"$out.console.log" 2>&1
 rc=$?
 [ -n "$pid" ] && kill "$pid" >/dev/null 2>&1 || true
 [ -n "${shotpid:-}" ] && kill "$shotpid" >/dev/null 2>&1 || true
 echo "$rc" > "$out.exitcode"
 echo "=== done rc=$rc $label ===" >> "$ROOT/rows234.log"
}
# Row 2: big fixture timing/working page, head and batch comparison, one iPhone run each.
runsuite "$HEADREPO" row2-head 1079-move-home-suite "$IPHONE" "$ROOT/row2/head-iphone-run1" shots
runsuite "$BATCHREPO" row2-batch 1079-move-home-suite "$IPHONE" "$ROOT/row2/batch-iphone-run1" shots
# Row 3: background during big copy, iPhone and iPad.
runsuite "$HEADREPO" row3-iphone 1079-move-background-suite "$IPHONE" "$ROOT/row3/iphone-run1" shots
runsuite "$HEADREPO" row3-ipad 1079-move-background-suite "$IPAD" "$ROOT/row3/ipad-run1" shots
# Row 4: kill during big copy and resume, iPhone three times.
for r in 1 2 3; do runsuite "$HEADREPO" "row4-iphone-run$r" 1079-move-kill-suite "$IPHONE" "$ROOT/row4/iphone-run$r" kill; done
