#!/bin/bash
set -u
kind=$1; mode=$2; src=$3; suite=$4
export GPUI_AGENT_TOKEN=proof524face${kind}
rm -rf /Users/devin/BuwizNsh/agents/e2e-ios-*
rm -f /tmp/watch524gate-${kind}.done /tmp/watch524gate-${kind}.log /tmp/facehelper-${kind}.log
python3 /tmp/watch524gateios.py "$src" /tmp/watch524gate-${kind}.done > /tmp/watch524gate-${kind}.log 2>&1 & WATCH=$!
/tmp/facehelper524.sh "$mode" /tmp/watch524gate-${kind}.done /tmp/facehelper-${kind}.log & FACE=$!
python3 /tmp/sample524cover.py "$kind" 150 >/dev/null 2>&1 & SAMPLE=$!
cd /Users/devin/repos/eBIRForms-524fix
PATH="/Users/devin/.rustup/toolchains/1.99.0-aarch64-apple-darwin/bin:$PATH" BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 EBIR_FACEID_REAL=1 NSH_TOOLS=/Users/devin/BuwizNsh/tools-88cc CARGO_TARGET_DIR=/Users/devin/BuwizNsh/target-gateface GPUI_AGENT_TOKEN="$GPUI_AGENT_TOKEN" just e2e ios "$suite" --accounts mock --record > /tmp/e2e524face-${kind}.log 2>&1
RC=$?; kill "$WATCH" "$FACE" "$SAMPLE" 2>/dev/null || true; echo $RC > /tmp/e2e524face-${kind}.rc; exit $RC
