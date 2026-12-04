#!/bin/bash
set -u
kind=$1
src=$2
suite=$3
rm -rf /Users/devin/BuwizNsh/agents/e2e-macos-*
rm -f /tmp/watch524gatemac-${kind}.log
if [ "$src" != none ]; then python3 /tmp/watch524mac.py "$src" > /tmp/watch524gatemac-${kind}.log 2>&1 & WATCH=$!; else WATCH=''; fi
cd /Users/devin/repos/eBIRForms-524fix
PATH="/Users/devin/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$PATH" BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 NSH_TOOLS=/Users/devin/BuwizNsh/tools-88cc CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-gateface GPUI_AGENT_TOKEN="${GPUI_AGENT_TOKEN:-proof-token}" just e2e macos "$suite" --accounts mock --record > /tmp/e2e524gatemac-${kind}.log 2>&1
RC=$?
[ -n "$WATCH" ] && kill "$WATCH" 2>/dev/null || true
echo $RC > /tmp/e2e524gatemac-${kind}.rc
exit $RC
